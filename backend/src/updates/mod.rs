pub mod common;
pub mod compose_configs;
pub mod digest;
pub mod engine;
pub mod handlers;
pub mod health_guard;
pub mod history;
pub mod registry_auth;

use crate::state::AppState;
use axum::routing::{get, post, Router};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/update/{name}", post(handlers::update_container_h))
        .route("/api/update-all", post(handlers::update_all_h))
        .route("/api/check-update/{name}", post(handlers::check_update_h))
        .route("/api/check-all", post(handlers::check_all_h))
        .route("/api/check-all/cancel", post(handlers::cancel_check_all_h))
        .route(
            "/api/history",
            get(history::get_history_h).delete(axum::routing::delete(history::delete_history_h)),
        )
        .route("/api/updates/retention", get(history::get_retention_h))
        .route(
            "/api/updates/retention",
            axum::routing::put(history::put_retention_h),
        )
        .route("/api/updates/retention/prune", post(history::post_prune_h))
}
