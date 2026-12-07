use axum::Router;

use crate::state::AppState;

pub fn register_routes() -> Router<AppState> {
    Router::new()
}
