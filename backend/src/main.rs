pub mod config;
use std::error::Error;

use axum::{Router, response::IntoResponse, routing::get};
use config::Configuration;
use sqlx::mysql::MySqlPoolOptions;

struct Pegawai {
    nama: String,
    jk: Option<String>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt().init();
    let config = Configuration::from_env()?;

    tracing::info!("connecting to database");
    let pool = MySqlPoolOptions::new()
        .max_connections(10)
        .connect(&config.db_url)
        .await?;
    tracing::info!("successfully connected to database");

    let pegawai = sqlx::query_as!(Pegawai, "select nama, jk from pegawai where stts_aktif = 1")
        .fetch_all(&pool)
        .await?;

    for p in pegawai {
        println!(
            "pegawai: {} | {}",
            p.nama,
            p.jk.unwrap_or("???".to_string())
        )
    }

    let app = Router::new().route("/", get(index));
    let address = "0.0.0.0:4343";
    let listener = tokio::net::TcpListener::bind(address).await.unwrap();
    tracing::info!("listening on {address}");
    axum::serve(listener, app).await;
    Ok(())
}

async fn index() -> impl IntoResponse {
    "Hello world"
}
