use crate::auth::AdminUser;
use crate::routes::settings::load_settings_map;
use crate::state::AppState;
use axum::{
    extract::{Query, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};

#[derive(Serialize, FromRow)]
pub struct AuditLogDto {
    pub id: i64,
    pub username: String,
    pub action: String,
    pub target: String,
    pub detail: String,
    pub created_at: String,
}

#[derive(Deserialize)]
pub struct PageQuery {
    pub page: Option<i64>,
}

#[derive(Serialize)]
pub struct PaginatedResponse<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    pub total_pages: i64,
}

pub async fn get_history_page_limit(pool: &SqlitePool) -> i64 {
    load_settings_map(pool)
        .await
        .ok()
        .and_then(|m| m.get("history_page_limit").cloned())
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(15)
        .clamp(5, 200)
}

pub async fn record_audit(
    pool: &SqlitePool,
    username: &str,
    action: &str,
    target: &str,
    detail: &str,
) {
    let _ = sqlx::query(
        "INSERT INTO audit_logs (username, action, target, detail) VALUES (?, ?, ?, ?)",
    )
    .bind(username)
    .bind(action)
    .bind(target)
    .bind(detail)
    .execute(pool)
    .await;
}

pub fn router() -> Router<AppState> {
    Router::new().route("/api/audit-logs", get(list_audit_logs))
}

async fn list_audit_logs(
    State(state): State<AppState>,
    _admin: AdminUser,
    Query(q): Query<PageQuery>,
) -> Result<Json<PaginatedResponse<AuditLogDto>>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let page_size = get_history_page_limit(&pool).await;
    let page = q.page.unwrap_or(1).max(1);
    let offset = (page - 1) * page_size;

    let total: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM audit_logs")
        .fetch_one(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    let items = sqlx::query_as::<_, AuditLogDto>(
        "SELECT id, username, action, target, detail, created_at FROM audit_logs ORDER BY id DESC LIMIT ? OFFSET ?",
    )
    .bind(page_size)
    .bind(offset)
    .fetch_all(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    let total_pages = ((total.0 + page_size - 1) / page_size).max(1);
    Ok(Json(PaginatedResponse {
        items,
        total: total.0,
        page,
        page_size,
        total_pages,
    }))
}
