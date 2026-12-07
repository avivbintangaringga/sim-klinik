use axum::{
    Router,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::get,
};
use tracing::info;

use crate::{extractor::Base64Path, state::AppState};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/{id}/pdf", get(get_pdf))
}

async fn get_pdf(
    State(state): State<AppState>,
    Base64Path(id): Base64Path,
) -> Result<impl IntoResponse, StatusCode> {
    info!("id: {id}");
    Ok(format!("path: {id}"))
}
