use crate::auth;
use crate::routes;
use crate::state::AppState;
use axum::Router;
use std::path::PathBuf;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;

pub fn resolve_static_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("static");
            if candidate.exists() {
                return candidate;
            }
        }
    }
    PathBuf::from("static")
}

pub fn build_app(state: AppState) -> Router {
    let static_dir = resolve_static_dir();

    Router::new()
        .merge(auth::router())
        .merge(routes::adms::router())
        .merge(routes::audit::router())
        .merge(routes::backups::router())
        .merge(routes::dashboard::router())
        .merge(routes::departments::router())
        .merge(routes::devices::router())
        .merge(routes::employees::router())
        .merge(routes::attendance::router())
        .merge(routes::settings::router())
        .merge(routes::reports::router())
        .fallback_service(ServeDir::new(static_dir))
        .layer(CorsLayer::permissive())
        .with_state(state)
}
