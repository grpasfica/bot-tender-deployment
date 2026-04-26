use reqwest::Client;
use serde_json::{json, Value};
use tokio::time::{interval, Duration};
use std::env;
use futures::future::join_all;

use crate::services::tender::dto::{AiDecision, AiTenderInput, TenderForManual};
use crate::services::tender::helpers::{
    extract_agencies_from_html, filter_active, filter_general_category, format_rupiah, load_sent_tenders, parse_tenders_from_json, save_sent_tender, extract_authenticity_token, is_it_by_keyword
};
use crate::services::tender::ai::{ai_classifier, ai_recommender};

pub async fn login_to_agency_lpse(client: &Client, agency_path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let username = match env::var("SPSE_USERNAME") {
        Ok(val) => val,
        Err(_) => return Ok(()), // Tidak ada kredensial, skip login
    };
    let password = match env::var("SPSE_PASSWORD") {
        Ok(val) => val,
        Err(_) => return Ok(()),
    };

    let login_page_url = format!("https://spse.inaproc.id/{}/eproc4/login", agency_path);
    
    // Ambil halaman login untuk csrf/authenticity token
    let res = client.get(&login_page_url).send().await?;
    let html = res.text().await?;

    let token = match extract_authenticity_token(&html) {
        Some(t) => t,
        None => {
            // Coba dari halaman depan jika eproc4/login tidak ada
            let url_html = format!("https://spse.inaproc.id/{}/lelang", agency_path);
            let h = client.get(&url_html).send().await?.text().await?;
            extract_authenticity_token(&h).unwrap_or_default()
        }
    };

    if token.is_empty() {
        println!("⚠️ [{}] Gagal mengekstrak login authenticity token.", agency_path);
        return Ok(());
    }

    // Lakukan POST login (Asumsi form data standar SPSE)
    // Parameter aktual mungkin bergantung pada versi SPSE (emisalnya j_username, j_password, dll)
    let login_post_url = format!("https://spse.inaproc.id/{}/eproc4/login", agency_path);
    let post_res = client.post(&login_post_url)
        .header("Referer", &login_page_url)
        .form(&[
            ("user_id", username.as_str()),
            ("password", password.as_str()),
            ("authenticityToken", token.as_str()),
        ])
        .send()
        .await?;

    if post_res.status().is_success() || post_res.status().is_redirection() {
        println!("🔐 [{}] Berhasil mencoba proses login.", agency_path);
    } else {
        println!("⚠️ [{}] Percobaan login mengembalikan status {}.", agency_path, post_res.status());
    }

    Ok(())
}

pub async fn run_bot() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::builder()
        .cookie_store(true)
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
        .timeout(Duration::from_secs(60))
        .build()?;

    println!("🌍 Sedang mengambil daftar seluruh LPSE...");
    let agencies = match extract_agencies_from_html(&client).await {
        Ok(data) => {
            println!("✅ Berhasil memuat {} agensi.", data.len());
            data
        }
        Err(e) => {
            eprintln!("❌ Gagal memuat daftar agensi: {}. Menggunakan default.", e);
            vec![
                crate::services::tender::dto::Agency { name: "Kominfo".to_string(), old_url: None, path: "komdigi".to_string() },
                crate::services::tender::dto::Agency { name: "Jakarta".to_string(), old_url: None, path: "jakarta".to_string() },
            ]
        }
    };

    let total = agencies.len();
    println!("🔄 Menjalankan job tender untuk {} agensi secara paralel (max 10 concurrent)...", total);

    // Proses agensi dalam kelompok 10 sekaligus (concurrent)
    const CONCURRENT_LIMIT: usize = 10;
    for (chunk_idx, chunk) in agencies.chunks(CONCURRENT_LIMIT).enumerate() {
        let start = chunk_idx * CONCURRENT_LIMIT + 1;
        let end = (start + chunk.len() - 1).min(total);
        println!("⚡ Memproses agensi {}-{} dari {}...", start, end, total);

        let tasks: Vec<_> = chunk.iter().map(|agency| {
            let client_clone = client.clone();
            let path = agency.path.clone();
            let name = agency.name.clone();
            tokio::spawn(async move {
                if let Err(e) = run_job(&client_clone, &path).await {
                    eprintln!("❌ Error job [{}]: {}", name, e);
                }
            })
        }).collect();

        join_all(tasks).await;
    }

    println!("✅ Selesai memproses semua {} agensi.", total);
    Ok(())
}

pub async fn start_background_job() {
    let mut ticker = interval(Duration::from_secs(60 * 10)); // 10 minutes

    println!("🤖 Bot background job berjalan. Cek tender tiap 10 menit...");

    loop {
        ticker.tick().await;

        if let Err(e) = run_bot().await {
            eprintln!("❌ Error menjalankan bot secara berkala: {}", e);
        }
    }
}

pub async fn send_telegram_message(
    client: &Client,
    text: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let bot_token = env::var("TELEGRAM_BOT_TOKEN")?;
    let chat_id = env::var("TELEGRAM_CHAT_ID")?;

    let url = format!(
        "https://api.telegram.org/bot{}/sendMessage",
        bot_token
    );

    client
        .post(&url)
        .json(&json!({
            "chat_id": chat_id,
            "text": text,
            "parse_mode": "Markdown"
        }))
        .send()
        .await?;

    Ok(())
}

pub async fn send_telegram_document(
    client: &Client,
    text: &str,
    filename: &str,
    file_bytes: Vec<u8>,
) -> Result<(), Box<dyn std::error::Error>> {
    let bot_token = env::var("TELEGRAM_BOT_TOKEN")?;
    let chat_id = env::var("TELEGRAM_CHAT_ID")?;

    let url = format!(
        "https://api.telegram.org/bot{}/sendDocument",
        bot_token
    );

    let part = reqwest::multipart::Part::bytes(file_bytes)
        .file_name(filename.to_string());
    
    let form = reqwest::multipart::Form::new()
        .text("chat_id", chat_id)
        .text("caption", text.to_string())
        .text("parse_mode", "Markdown")
        .part("document", part);

    client
        .post(&url)
        .multipart(form)
        .send()
        .await?;

    Ok(())
}

fn format_tender_message(
    t: &TenderForManual,
    agency_path: &str,
    ai: Option<&AiDecision>,
) -> String {
    let ai_block = if let Some(ai) = ai {
        format!(
            "🤖 *AI Recommendation*\n• Rekomendasi: *{}*\n• Score: {}\n• Alasan: {}",
            ai.recommendation,
            ai.score,
            ai.reason
        )
    } else {
        "🤖 AI: Tidak tersedia".to_string()
    };

    let metode = t.metode_pengadaan.as_deref().unwrap_or("-");
    let hps = t.hps_rupiah.map(format_rupiah).unwrap_or("Tidak diketahui".into());

    let detail_path = if t.jenis == "pl" {
        format!("nontender/{}/pengumumanpl", t.kode)
    } else {
        format!("lelang/{}/pengumumanlelang", t.kode)
    };

    format!(
        "📢 *Tender IT Ditemukan*\n\n\
         🏷️ *{}*\n\n\
         🏢 Instansi: {}\n\
         💰 HPS: {}\n\
         📌 Metode: {}\n\n\
         {}\n\n\
         🔗 *Detail:*\nhttps://spse.inaproc.id/{}/{}",
        t.nama,
        t.instansi,
        hps,
        metode,
        ai_block,
        agency_path,
        detail_path
    )
}

pub async fn run_job(client: &Client, agency_path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let url_html = format!("https://spse.inaproc.id/{}/lelang", agency_path);
    let html = client
        .get(&url_html)
        .send()
        .await?
        .text()
        .await?;

    let token = match extract_authenticity_token(&html) {
        Some(t) => t,
        None => return Err("Authenticity Token not found".into()),
    };

    // STEP 2 — FETCH JSON
    use chrono::Datelike;
    let current_year = chrono::Utc::now().year();
    let years = [current_year, current_year + 1];
    let endpoints = ["lelang", "pl"];

    let mut all_tenders = Vec::new();

    for endpoint in endpoints {
        for year in years {
            let url_json = format!(
                "https://spse.inaproc.id/{}/dt/{}?tahun={}",
                agency_path,
                endpoint,
                year
            );

            let mut start_idx = 0;
            let length = 50;

            loop {
                let json_res = client
                    .post(&url_json)
                    .header("X-Requested-With", "XMLHttpRequest")
                    .header("Accept", "application/json")
                    .form(&[
                        ("draw", "1"),
                        ("start", &start_idx.to_string()),
                        ("length", &length.to_string()),
                        ("authenticityToken", token.as_str()),
                    ])
                    .send()
                    .await;

                match json_res {
                    Ok(res) => {
                        if let Ok(json) = res.json::<Value>().await {
                            let tenders = parse_tenders_from_json(&json, endpoint);
                            let fetched_count = tenders.len();

                            if fetched_count > 0 {
                                all_tenders.extend(tenders);
                                start_idx += length;
                            } 
                            
                            if fetched_count < length {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    Err(e) => {
                        eprintln!("⚠️ Fetch error for {} (endpoint: {}) at start {}: {}", agency_path, endpoint, start_idx, e);
                        break;
                    }
                }
            }
        }
    }

    let tenders = all_tenders;

    let general_tenders = filter_general_category(&tenders);
    let mut target_tenders = filter_active(&general_tenders);
    
    let mut sent = load_sent_tenders();
    let _before_count = target_tenders.len();
    target_tenders.retain(|t| !sent.contains(&t.kode));
    
    if target_tenders.is_empty() {
        println!("ℹ️ [{}]: 0 new tenders ({} skipped).", agency_path, _before_count);
        return Ok(());
    }

    // === FILTER KEYWORD DULU — hemat AI call ===
    let keyword_matched: Vec<&TenderForManual> = target_tenders
        .iter()
        .filter(|t| is_it_by_keyword(&t.nama, t.kategori.as_deref()))
        .collect();

    let total_new = target_tenders.len();
    let total_keyword = keyword_matched.len();

    println!(
        "🔎 [{}] {} tender baru | {} lolos keyword | {} diabaikan",
        agency_path, total_new, total_keyword, total_new - total_keyword
    );

    if keyword_matched.is_empty() {
        return Ok(());
    }

    for t in keyword_matched.iter() {
        let ai_input = AiTenderInput {
            nama: t.nama.clone(),
            instansi: t.instansi.clone(),
            tahapan: t.tahapan.clone(),
            hps_rupiah: t.hps_rupiah,
            kategori: t.kategori.clone(),
            metode_pengadaan: t.metode_pengadaan.clone(),
            metode_evaluasi: t.metode_evaluasi.clone(),
            nilai_kontrak: t.nilai_kontrak_rupiah,
        };

        // Tender sudah lolos keyword pre-filter. Konfirmasi via AI.
        let mut ai_used = true;
        let is_it_tender: bool;

        match ai_classifier(client, &ai_input).await {
            Ok(c) => {
                is_it_tender = c.is_it;
            }
            Err(e) => {
                eprintln!("⚠️ Classifier AI Error [{}]: {}. Keyword match = true, lanjutkan.", t.nama, e);
                ai_used = false;
                is_it_tender = true; // sudah lolos keyword pre-filter, anggap relevan
            }
        }

        if !is_it_tender {
            continue;
        }

        println!("✅ FOUND IT TENDER: {}", t.nama);

        let recommendation = if ai_used {
            match ai_recommender(client, &ai_input).await {
                Ok(r) => Some(r),
                Err(e) => {
                    eprintln!("⚠️ Recommender Error [{}]: {}", t.nama, e);
                    None
                }
            }
        } else {
            None
        };
        
        // If AI recommends it, we try to download the Uraian Singkat Pekerjaan PDF
        let mut pdf_bytes: Option<(String, Vec<u8>)> = None;
        let mut download_error: Option<String> = None;
        
        if recommendation.as_ref().map(|r| r.recommendation.to_lowercase() == "go").unwrap_or(false) {
            // Coba login sebelum mengakses detail dan mengunduh PDF rahasia
            if let Err(e) = login_to_agency_lpse(client, agency_path).await {
                eprintln!("⚠️ Gagal login ke [{}]: {}", agency_path, e);
            }
            
            let detail_path = if t.jenis == "pl" {
                format!("nontender/{}/pengumumanpl", t.kode)
            } else {
                format!("lelang/{}/pengumumanlelang", t.kode)
            };
            let referer_path = if t.jenis == "pl" { "nontender" } else { "lelang" };

            let detail_url = format!("https://spse.inaproc.id/{}/{}", agency_path, detail_path);
            match client.get(&detail_url)
                .header("Referer", format!("https://spse.inaproc.id/{}/{}", agency_path, referer_path))
                .send().await {
                Ok(resp) => {
                    if let Ok(html) = resp.text().await {
                        // Extract Uraian Singkat Pekerjaan link
                        let re_row = regex::Regex::new(r"(?is)<tr>\s*<th[^>]*>[^<]*Uraian Singkat Pekerjaan.*?</tr>").unwrap();
                        if let Some(mat) = re_row.find(&html) {
                            let re_href = regex::Regex::new(r#"href="([^"]+)""#).unwrap();
                            if let Some(href_cap) = re_href.captures(mat.as_str()) {
                                let pdf_url = href_cap[1].to_string();
                                let full_pdf_url = if pdf_url.starts_with("http") {
                                    pdf_url
                                } else {
                                    format!("https://spse.inaproc.id{}", pdf_url)
                                };
                                
                                match client.get(&full_pdf_url)
                                    .header("Referer", &detail_url)
                                    .send().await {
                                    Ok(pdf_resp) => {
                                        if pdf_resp.status().is_success() {
                                            if let Ok(bytes) = pdf_resp.bytes().await {
                                                // Assuming it's a pdf based on usual LPSE behavior
                                                pdf_bytes = Some((format!("Uraian_{}.pdf", t.kode), bytes.to_vec()));
                                            } else {
                                                download_error = Some("Gagal membaca file PDF".into());
                                            }
                                        } else {
                                            download_error = Some(format!("HTTP Error {}", pdf_resp.status()));
                                        }
                                    }
                                    Err(e) => download_error = Some(format!("Gagal download PDF: {}", e)),
                                }
                            } else {
                                download_error = Some("Link PDF tidak ditemukan di baris Uraian Singkat Pekerjaan".into());
                            }
                        } else {
                            download_error = Some("Baris Uraian Singkat Pekerjaan tidak ditemukan".into());
                        }
                    }
                }
                Err(e) => {
                    download_error = Some(format!("Gagal membuka halaman detail: {}", e));
                }
            }
        }

        let mut message = format_tender_message(t, agency_path, recommendation.as_ref());
        if let Some(err) = download_error {
            message.push_str(&format!("\n\n⚠️ *Gagal Auto-Download Dokumen:*\n_{}_", err));
        }

        if let Some((filename, bytes)) = pdf_bytes {
            if let Err(e) = send_telegram_document(client, &message, &filename, bytes).await {
                eprintln!("❌ Telegram Error (With Document): {}", e);
            } else {
                println!("🚀 Terkirim: {}", t.nama);
                let _ = save_sent_tender(&t.kode);
                sent.insert(t.kode.clone());
            }
        } else {
            if let Err(e) = send_telegram_message(client, &message).await {
                eprintln!("❌ Telegram Error (Message Only): {}", e);
            } else {
                println!("🚀 Terkirim: {}", t.nama);
                let _ = save_sent_tender(&t.kode);
                sent.insert(t.kode.clone());
            }
        }
        
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    Ok(())
}
