use crate::{config::Configuration, state::AppState};
use anyhow::Result;
use axum::{Router, extract::State, response::IntoResponse, routing::get};
use sqlx::mysql::MySqlPoolOptions;
use tracing::info;

pub async fn app() -> Result<()> {
    let config = Configuration::from_env()?;

    info!("connecting to database");
    let pool = MySqlPoolOptions::new()
        .max_connections(10)
        .connect(&config.db_url)
        .await?;

    info!("successfully connected to database");

    let app = Router::new()
        .route("/", get(index))
        .with_state(AppState { db: pool });
    let address = "0.0.0.0:4343";
    let listener = tokio::net::TcpListener::bind(address).await?;
    info!("listening on {address}");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            info!("shutting down...")
        })
        .await?;
    Ok(())
}

struct Pegawai {
    nama: String,
    jk: Option<String>,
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
