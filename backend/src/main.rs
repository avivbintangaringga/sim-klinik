use tracing::error;

mod app;
mod config;
mod database;
mod extractor;
mod models;
mod report;
mod routes;
mod state;
mod typst_generator;
mod utils;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().init();
    match app::app().await {
        Err(msg) => {
            error!("failed to start app: {msg}");
        }
        _ => {}
    }
}
