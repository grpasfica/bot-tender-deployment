use serde::{Serialize, Deserialize};

#[derive(Debug, Clone)]
pub struct AiTenderInput {
    pub nama: String,
    pub instansi: String,
    pub tahapan: String,
    pub hps_rupiah: Option<u64>,
    pub kategori: Option<String>,
    pub metode_pengadaan: Option<String>,
    pub metode_evaluasi: Option<String>,
    pub nilai_kontrak: Option<u64>,
}

#[derive(Debug, Clone)]
pub enum TenderStatus {
    Aktif,
    Batal,
    Selesai,
    #[allow(dead_code)]
    Lainnya(String),
}

#[derive(Debug, Clone)]
pub struct TenderForManual {
    pub jenis: String,
    pub kode: String,
    pub nama: String,
    pub instansi: String,
    pub tahapan: String,

    pub metode_pengadaan: Option<String>,
    pub metode_evaluasi: Option<String>,
    pub kategori: Option<String>,

    pub hps_rupiah: Option<u64>,
    pub nilai_kontrak_rupiah: Option<u64>,

    pub status: TenderStatus,
}

#[derive(Debug, Deserialize)]
pub struct AiClassification {
    pub is_it: bool,
    #[allow(dead_code)]
    pub reason: String,
}

#[derive(Debug, Deserialize)]
pub struct AiDecision {
    pub recommendation: String, // GO | NO-GO | REVIEW
    pub score: u8,               // 0 - 100
    pub reason: String,
}

// OPENWEBUI STRUCT
#[derive(Serialize)]
pub struct ChatRequest {
    pub model: String,
    pub temperature: f32,
    pub messages: Vec<Message>,
}

#[derive(Serialize)]
pub struct Message {
    pub role: String,
    pub content: String,
}

#[derive(Deserialize)]
pub struct ChatResponse {
    pub choices: Vec<Choice>,
}

#[derive(Deserialize)]
pub struct Choice {
    pub message: MessageContent,
}

#[derive(Deserialize)]
pub struct MessageContent {
    pub content: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Agency {
    pub name: String,
    #[serde(rename = "oldUrl")]
    #[allow(dead_code)]
    pub old_url: Option<String>,
    #[serde(rename = "newUrlPath")]
    pub path: String,
}
