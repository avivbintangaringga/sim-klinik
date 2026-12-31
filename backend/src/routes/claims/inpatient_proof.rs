use axum::{Router, extract::State, response::IntoResponse, routing::get};
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, prelude::FromRow};
use uuid::Uuid;

use crate::{extractor::Base64Path, models::AppError, state::AppState};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/", get(handle_get))
}

async fn handle_get(
    State(state): State<AppState>,
    Base64Path(inpatient_id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    Ok(())
}
