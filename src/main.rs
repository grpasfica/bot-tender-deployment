pub mod services;

use actix_web::{App, HttpServer};
use dotenv::dotenv;
use std::env;

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    dotenv().ok();

    // Spawn the background scheduler
    tokio::spawn(async move {
        services::tender::service::start_background_job().await;
    });

    let port = env::var("PORT").unwrap_or_else(|_| "8080".to_string());
    println!("🚀 Starting server on 0.0.0.0:{}", port);

    HttpServer::new(move || {
        App::new()
            .configure(services::tender::routes::configure)
    })
    .bind(format!("0.0.0.0:{}", port))?
    .run()
    .await
}
