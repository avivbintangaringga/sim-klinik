use axum::Router;

use crate::state::AppState;

pub mod auth;
pub mod claims;
pub mod errors;
pub mod examinations;
pub mod inpatients;
pub mod resume;
pub mod uploads;
pub mod users;
pub mod warrants;

pub fn setup_routes() -> Router<AppState> {
    let api_routes = Router::new()
        .nest("/auth", auth::register_routes())
        .nest("/claims", claims::register_routes())
        .nest("/examinations", examinations::register_routes())
        .nest("/inpatients", inpatients::register_routes())
        .nest("/resume", resume::register_routes())
        .nest("/uploads", uploads::register_routes())
        .nest("/users", users::register_routes())
        .nest("/warrants", warrants::register_routes());

    Router::new().nest("/api", api_routes)
}
