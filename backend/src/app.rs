use crate::{config::Configuration, database, state::AppState};
use anyhow::Result;
use axum::{Router, extract::State, response::IntoResponse, routing::get};
use tracing::info;

pub async fn app() -> Result<()> {
    let config = Configuration::from_env()?;
    let pool = database::connect(&config.db_url).await?;
    let app = Router::new()
        .route("/", get(index))
        .with_state(AppState { db: pool.clone() });
    let address = format!("0.0.0.0:{}", config.port);
    let listener = tokio::net::TcpListener::bind(&address).await?;
    info!("listening on {address}");
    axum::serve(listener, app)
        .with_graceful_shutdown(on_shutdown_signal())
        .await?;
    pool.close().await;
    Ok(())
}

async fn on_shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    info!("shutting down...");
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
