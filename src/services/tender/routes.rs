use actix_web::{web, HttpResponse};
use crate::services::tender::service::run_bot;

// Simple endpoint to trigger bot manually or check status
pub async fn trigger_bot() -> HttpResponse {
    tokio::spawn(async move {
        println!("🚀 Manual trigger activated...");
        if let Err(e) = run_bot().await {
            eprintln!("❌ Error on manual trigger: {}", e);
        }
    });

    HttpResponse::Ok().json(serde_json::json!({
        "status": "success",
        "message": "Bot triggered manually in background"
    }))
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/api/tender")
            .route("/trigger", web::post().to(trigger_bot))
    );
}
