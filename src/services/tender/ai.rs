use reqwest::Client;
use regex::Regex;
use std::env;
use std::time::Duration;

use crate::services::tender::dto::{
    AiClassification, AiDecision, AiTenderInput, ChatRequest, ChatResponse, Message
};
use crate::services::tender::helpers::format_rupiah;

const OPENWEBUI_URL: &str = "https://openwebui.3ddm.my.id/api/chat/completions";
const AI_MODEL: &str = "llama3.1:latest";

pub fn build_classifier_prompt(t: &AiTenderInput) -> String {
    format!(
r#"
Data tender:
Nama: {}
Instansi: {}
Tahapan: {}
Kategori: {}

Tugas kamu:
1. Klasifikasikan: Apakah tender ini berhubungan dengan IT / Software / Hardware / Jaringan / Digital?
2. Jawab BOOLEAN (true/false) pada field "is_it".
3. Berikan alasan sangat singkat.

WAJIB jawab dalam format JSON berikut:
{{
  "is_it": true,
  "reason": "singkat"
}}
"#,
        t.nama,
        t.instansi,
        t.tahapan,
        t.kategori.clone().unwrap_or("-".into())
    )
}

pub fn build_recommender_prompt(t: &AiTenderInput) -> String {
    let hps = t.hps_rupiah
        .map(format_rupiah)
        .unwrap_or("Tidak diketahui".into());
    
    let kontrak = t.nilai_kontrak
        .map(format_rupiah)
        .unwrap_or("-".into());

    format!(
r#"
Data tender:
Nama: {}
Instansi: {}
Tahapan: {}
Kategori: {}
Metode Pengadaan: {}
Metode Evaluasi: {}
HPS: {}
Nilai Kontrak: {}

Tugas kamu:
1. Analisis apakah tender ini LAYAK (GO) atau TIDAK (NO-GO) untuk diikuti oleh perusahaan IT Software House.
2. Berikan skor kelayakan (0–100).
3. Berikan alasan singkat (maks 2 kalimat).

WAJIB jawab dalam format JSON berikut:
{{
  "recommendation": "GO | NO-GO | REVIEW",
  "score": 0,
  "reason": "alasan singkat"
}}
"#,
        t.nama,
        t.instansi,
        t.tahapan,
        t.kategori.clone().unwrap_or("-".into()),
        t.metode_pengadaan.clone().unwrap_or("-".into()),
        t.metode_evaluasi.clone().unwrap_or("-".into()),
        hps,
        kontrak
    )
}

pub async fn ai_classifier(
    client: &Client,
    tender: &AiTenderInput,
) -> Result<AiClassification, Box<dyn std::error::Error>> {
    let api_key = env::var("OPENWEBUI_API_KEY")
        .expect("OPENWEBUI_API_KEY belum diset");

    let body = ChatRequest {
        model: AI_MODEL.into(),
        temperature: 0.1, // Low temp for classification
        messages: vec![
            Message {
                role: "system".into(),
                content: "Kamu adalah sistem klasifikasi tender IT otomatis.".into(),
            },
            Message {
                role: "user".into(),
                content: build_classifier_prompt(tender),
            },
        ],
    };

    let resp = client
        .post(OPENWEBUI_URL)
        .header("Authorization", format!("Bearer {}", api_key))
        .timeout(Duration::from_secs(30))
        .json(&body)
        .send()
        .await?
        .json::<ChatResponse>()
        .await?;

    let raw = resp.choices.get(0)
        .ok_or("AI Classifier tidak mengembalikan response")?
        .message.content.clone();

    // Clean up markdown code blocks if present
    let raw_clean = clean_json_response(&raw);

    let decision: AiClassification = serde_json::from_str(&raw_clean)?;
    Ok(decision)
}

pub async fn ai_recommender(
    client: &Client,
    tender: &AiTenderInput,
) -> Result<AiDecision, Box<dyn std::error::Error>> {
    let api_key = env::var("OPENWEBUI_API_KEY")
        .expect("OPENWEBUI_API_KEY belum diset");

    let body = ChatRequest {
        model: AI_MODEL.into(),
        temperature: 0.2,
        messages: vec![
            Message {
                role: "system".into(),
                content: "Kamu adalah analis bisnis senior untuk software house.".into(),
            },
            Message {
                role: "user".into(),
                content: build_recommender_prompt(tender),
            },
        ],
    };

    let resp = client
        .post(OPENWEBUI_URL)
        .header("Authorization", format!("Bearer {}", api_key))
        .timeout(Duration::from_secs(30))
        .json(&body)
        .send()
        .await?
        .json::<ChatResponse>()
        .await?;

    let raw = resp.choices.get(0)
        .ok_or("AI Recommender tidak mengembalikan response")?
        .message.content.clone();

    // Clean up markdown code blocks if present
    let raw_clean = clean_json_response(&raw);

    let decision: AiDecision = serde_json::from_str(&raw_clean)?;
    Ok(decision)
}

pub fn clean_json_response(raw: &str) -> String {
    let re = Regex::new(r"```json\s*([\s\S]*?)\s*```").unwrap();
    if let Some(caps) = re.captures(raw) {
        return caps[1].to_string();
    }
    raw.replace("```", "").trim().to_string()
}
