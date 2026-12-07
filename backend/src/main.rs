mod config;
mod state;

use std::{error::Error, sync::Arc};

use axum::{Router, extract::State, response::IntoResponse, routing::get};
use config::Configuration;
use sqlx::mysql::MySqlPoolOptions;

use crate::state::AppState;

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

    let app = Router::new()
        .route("/", get(index))
        .with_state(AppState { db: pool });
    let address = "0.0.0.0:4343";
    let listener = tokio::net::TcpListener::bind(address).await.unwrap();
    tracing::info!("listening on {address}");
    axum::serve(listener, app).await;
    Ok(())
}

async fn index(State(state): State<AppState>) -> impl IntoResponse {
    let pegawai = sqlx::query_as!(Pegawai, "select nama, jk from pegawai where stts_aktif = 1")
        .fetch_all(&state.db)
        .await;

    if let Ok(pegawai) = pegawai {
        for p in pegawai {
            println!(
                "pegawai: {} | {}",
                p.nama,
                p.jk.unwrap_or("???".to_string())
            )
        }
    }

    "HELLO"
}
