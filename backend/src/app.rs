use crate::{config::Configuration, database, routes::setup_routes, state::AppState};
use anyhow::Result;
use tracing::info;

pub async fn app() -> Result<()> {
    let config = Configuration::from_env()?;
    let pool = database::connect(&config.db_url).await?;
    let app = setup_routes().with_state(AppState { db: pool.clone() });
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
