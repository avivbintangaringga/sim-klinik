use axum::{Router, routing::get};

use crate::state::AppState;

pub mod auth;
pub mod errors;
pub mod examination;
pub mod resume;
pub mod users;

pub fn setup_routes() -> Router<AppState> {
    Router::new().route("/", get(errors::index))
}
