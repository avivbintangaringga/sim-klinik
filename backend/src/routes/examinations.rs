use axum::{
    Router,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::get,
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use tracing::info;

use crate::state::AppState;

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/{id}/pdf", get(get_pdf))
}

async fn get_pdf(
    State(state): State<AppState>,
    Path(encoded_id): Path<String>,
) -> Result<impl IntoResponse, StatusCode> {
    let id_bytes = URL_SAFE_NO_PAD
        .decode(encoded_id)
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    let id = String::from_utf8(id_bytes).map_err(|_| StatusCode::BAD_REQUEST)?;
    info!("id: {id}");
    Ok(format!("path: {id}"))
}
