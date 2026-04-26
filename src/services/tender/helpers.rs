use regex::Regex;
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::fs::OpenOptions;
use std::io::Write;
use crate::services::tender::dto::{Agency, TenderForManual, TenderStatus};

pub fn extract_authenticity_token(html: &str) -> Option<String> {
    let re = Regex::new(r"authenticityToken\s*=\s*'([a-f0-9]+)'").ok()?;
    re.captures(html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

pub fn strip_html(input: &str) -> String {
    let re = Regex::new(r"<[^>]*>").unwrap();
    re.replace_all(input, "").trim().to_string()
}

pub fn is_it_by_keyword(nama: &str, kategori: Option<&str>) -> bool {
    let keywords = [
        "software", "hardware", "aplikasi", "server", "jaringan",
        "komputer", "laptop", "cctv", "internet", "web",
        "sistem informasi", "teknologi informasi", "komunikasi",
        "bandwidth", "pc", "lisensi", "kamera", "wifi"
    ];
    let combined = format!("{} {}", nama.to_lowercase(), kategori.unwrap_or("").to_lowercase());
    keywords.iter().any(|k| combined.contains(k))
}

pub fn parse_rupiah(value: &str) -> Option<u64> {
    let v = value.replace(".", "").replace(",", ".");

    if let Some(num) = v.strip_suffix(" M") {
        let n: f64 = num.trim().parse().ok()?;
        return Some((n * 1_000_000_000.0) as u64);
    }

    if let Some(num) = v.strip_suffix(" Jt") {
        let n: f64 = num.trim().parse().ok()?;
        return Some((n * 1_000_000.0) as u64);
    }

    v.trim().parse::<u64>().ok()
}

pub fn format_rupiah(value: u64) -> String {
    let s = value.to_string();
    let mut result = String::new();
    let mut count = 0;

    for ch in s.chars().rev() {
        if count == 3 {
            result.push('.');
            count = 0;
        }
        result.push(ch);
        count += 1;
    }

    format!("Rp {}", result.chars().rev().collect::<String>())
}

pub fn map_status(tahapan: &str) -> TenderStatus {
    let t = tahapan.to_lowercase();

    if t.contains("batal") || t.contains("gagal") {
        TenderStatus::Batal
    } else if t.contains("selesai") {
        TenderStatus::Selesai
    } else if is_tahapan_aktif(&t) {
        TenderStatus::Aktif
    } else {
        TenderStatus::Lainnya(tahapan.to_string())
    }
}

pub fn map_row_to_tender(row: &Vec<Value>, jenis: &str) -> Option<TenderForManual> {
    let nama_raw = row.get(1)?.as_str()?;
    let tahapan = row.get(3)?.as_str()?.to_string();

    let is_pl = jenis == "pl";

    Some(TenderForManual {
        jenis: jenis.to_string(),
        kode: row.get(0)?.as_str()?.to_string(),
        nama: strip_html(nama_raw),
        instansi: row.get(2)?.as_str()?.to_string(),
        tahapan: tahapan.clone(),

        metode_pengadaan: row.get(5).and_then(|v| v.as_str()).map(String::from),
        metode_evaluasi: if is_pl { None } else { row.get(7).and_then(|v| v.as_str()).map(String::from) },
        kategori: row.get(if is_pl { 6 } else { 8 }).and_then(|v| v.as_str()).map(String::from),

        hps_rupiah: row.get(4).and_then(|v| v.as_str()).and_then(parse_rupiah),
        nilai_kontrak_rupiah: row.get(if is_pl { 8 } else { 10 }).and_then(|v| v.as_str()).and_then(parse_rupiah),

        status: map_status(&tahapan),
    })
}   

pub fn parse_tenders_from_json(json: &Value, jenis: &str) -> Vec<TenderForManual> {
    let rows = match json.get("data").and_then(|v| v.as_array()) {
        Some(r) => r,
        None => return Vec::new(),
    };

    rows.iter()
        .filter_map(|row| row.as_array())
        .filter_map(|row| map_row_to_tender(row, jenis))
        .collect()
}

pub fn filter_active(tenders: &[TenderForManual]) -> Vec<TenderForManual> {
    tenders
        .iter()
        .cloned()
        .filter(|t| matches!(t.status, TenderStatus::Aktif))
        .collect()
}

pub fn is_tahapan_aktif(tahapan: &str) -> bool {
    let t = tahapan.to_lowercase();

    let tahapan_aktif = [
        "pengumuman pascakualifikasi",
        "pendaftaran dan pengambilan dokumen",
        "pemberian penjelasan",
        "upload dokumen penawaran",
        "evaluasi penawaran",
        "evaluasi kualifikasi",
        "pendaftaran"
    ];

    tahapan_aktif.iter().any(|k| t.contains(k))
}

pub fn filter_general_category(
    tenders: &[TenderForManual],
) -> Vec<TenderForManual> {
    tenders
        .iter()
        .cloned()
        .filter(|t| {
            t.kategori
                .as_ref()
                .map(|k| !k.trim().is_empty())
                .unwrap_or(false)
        })
        .collect()
}

fn get_storage_path() -> String {
    let dir = std::env::var("STORAGE_PATH").unwrap_or_else(|_| ".".to_string());
    format!("{}/sent_tenders.txt", dir)
}

pub fn load_sent_tenders() -> HashSet<String> {
    fs::read_to_string(get_storage_path())
        .unwrap_or_default()
        .lines()
        .map(|s| s.to_string())
        .collect()
}

pub fn save_sent_tender(kode: &str) -> std::io::Result<()> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(get_storage_path())?;

    writeln!(file, "{}", kode)?;
    Ok(())
}

pub async fn extract_agencies_from_html(client: &reqwest::Client) -> Result<Vec<Agency>, Box<dyn std::error::Error>> {
    let main_html = client.get("https://spse.inaproc.id/").send().await?.text().await?;
    
    let re_chunk = Regex::new(r"static/chunks/(785-[a-f0-9]+)\.js")?;
    let chunk_name = re_chunk.captures(&main_html)
        .ok_or("Chunk not found")?[1].to_string();
        
    let js_url = format!("https://spse.inaproc.id/_next/static/chunks/{}.js", chunk_name);
    let js_content = client.get(&js_url).send().await?.text().await?;
    
    let start_marker = "[{name:";
    let mut search_idx = 0;
    
    let mut target_raw_array = String::new();
    let mut found_target = false;

    while let Some(pos) = js_content[search_idx..].find(start_marker) {
        let abs_start = search_idx + pos;
        
        let mut bracket_count = 0;
        let mut end_idx = abs_start;
        let mut found_end_local = false;
        let mut in_string = false;
        let mut escape = false;

        for (i, c) in js_content[abs_start..].char_indices() {
             if in_string {
                if escape {
                    escape = false;
                } else if c == '\\' {
                    escape = true;
                } else if c == '"' {
                    in_string = false;
                }
            } else {
                match c {
                    '"' => in_string = true,
                    '[' => bracket_count += 1,
                    ']' => {
                        bracket_count -= 1;
                        if bracket_count == 0 {
                            end_idx = abs_start + i + 1;
                            found_end_local = true;
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
        
        if found_end_local {
            let candidate_raw = &js_content[abs_start..end_idx];
            if candidate_raw.contains("newUrlPath") && candidate_raw.contains("Provinsi") {
                target_raw_array = candidate_raw.to_string();
                found_target = true;
                break;
            }
        }
        
        search_idx = abs_start + 1;
    }

    if !found_target {
        return Err("Could not find invalid agency array containing Jakarta".into());
    }

    let raw_array = target_raw_array.as_str();
    
    let json_str = raw_array
        .replace("name:", "\"name\":")
        .replace("oldUrl:", "\"oldUrl\":")
        .replace("newUrlPath:", "\"newUrlPath\":");
        
    let agencies: Vec<Agency> = serde_json::from_str(&json_str)?;
    
    let valid_agencies: Vec<Agency> = agencies.into_iter()
        .filter(|a| {
            let n = a.name.to_lowercase();
            !n.contains("latihan") && 
            !n.contains("test") && 
            !n.contains("local development") &&
            !n.contains("dev") &&
            !n.contains("uji coba")
        })
        .collect();

    Ok(valid_agencies)
}
