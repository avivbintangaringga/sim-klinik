use std::sync::Arc;

use crate::{
    config::Configuration, database, routes::setup_routes, state::AppState,
    typst_generator::TypstGenerator,
};
use anyhow::Result;
use tracing::info;
use typst_as_lib::{TypstEngine, typst_kit_options::TypstKitFontOptions};

pub async fn app() -> Result<()> {
    let config = Configuration::from_env()?;
    let pool = database::connect(&config.db_url).await?;
    let typst_engine = TypstEngine::builder()
        .with_file_system_resolver("./resources/templates")
        .with_file_system_resolver("./resources/images")
        .with_package_file_resolver()
        .search_fonts_with(
            TypstKitFontOptions::default()
                .include_system_fonts(false)
                .include_dirs(["./resources/fonts"]),
        )
        .comemo_evict_max_age(Some(60))
        .build();

    let state = AppState {
        db: pool.clone(),
        typst: Arc::new(TypstGenerator::new(typst_engine)),
    };
    let app = setup_routes().with_state(state);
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
