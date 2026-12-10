use crate::app::{company::handler, state::AppState};
use axum::{
    Router,
    routing::{get, post},
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", post(handler::create_company))
        .route("/{company_id}/apply", post(handler::apply_to_company))
        .route(
            "/applications/{id}/approve",
            post(handler::approve_application),
        )
        .route(
            "/applications/{id}/reject",
            post(handler::reject_application),
        )
        .route("/{company_id}/members", get(handler::list_members))
}
