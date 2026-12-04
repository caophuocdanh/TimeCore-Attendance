use crate::app_config::{AppConfig, APP_VERSION};
use crate::auth::{AdminUser, AuthUser};
use crate::routes::audit::record_audit;
use crate::state::AppState;
use axum::{
    extract::State,
    http::{header, StatusCode},
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Serialize, Deserialize, Clone)]
pub struct AppSettingsDto {
    pub split_time: String,
    pub company_name: String,
    pub auto_sync_enabled: String,
    pub auto_sync_mode: String,
    pub auto_sync_interval_minutes: String,
    pub auto_sync_fixed_times: String,
    pub device_idle_timeout_minutes: String,
    pub history_page_limit: String,
    pub auto_backup_device_enabled: String,
    pub auto_backup_device_time: String,
    pub auto_backup_keep_count: String,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/version", get(get_version))
        .route("/api/settings", get(get_settings).put(update_settings))
        .route("/api/system/backup-db", get(download_db_backup))
}

async fn get_version() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "version": APP_VERSION,
        "name": "Phần mềm Chấm công Đơn giản"
    }))
}

pub async fn load_settings_map(pool: &sqlx::SqlitePool) -> Result<HashMap<String, String>, sqlx::Error> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value FROM settings")
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().collect())
}

pub async fn get_idle_timeout_minutes(pool: &sqlx::SqlitePool) -> u64 {
    sqlx::query_scalar::<_, String>(
        "SELECT value FROM settings WHERE key = 'device_idle_timeout_minutes'",
    )
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
    .and_then(|v| v.parse::<u64>().ok())
    .unwrap_or(5)
}

async fn get_settings(
    State(state): State<AppState>,
    _auth: AuthUser,
) -> Result<Json<AppSettingsDto>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let map = load_settings_map(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    Ok(Json(AppSettingsDto {
        split_time: map.get("split_time").cloned().unwrap_or_else(|| "12:00".to_string()),
        company_name: map.get("company_name").cloned().unwrap_or_default(),
        auto_sync_enabled: map.get("auto_sync_enabled").cloned().unwrap_or_else(|| "false".to_string()),
        auto_sync_mode: map.get("auto_sync_mode").cloned().unwrap_or_else(|| "interval".to_string()),
        auto_sync_interval_minutes: map.get("auto_sync_interval_minutes").cloned().unwrap_or_else(|| "30".to_string()),
        auto_sync_fixed_times: map.get("auto_sync_fixed_times").cloned().unwrap_or_else(|| "08:30,12:30,17:45".to_string()),
        device_idle_timeout_minutes: map.get("device_idle_timeout_minutes").cloned().unwrap_or_else(|| "5".to_string()),
        history_page_limit: map.get("history_page_limit").cloned().unwrap_or_else(|| "15".to_string()),
        auto_backup_device_enabled: map.get("auto_backup_device_enabled").cloned().unwrap_or_else(|| "false".to_string()),
        auto_backup_device_time: map.get("auto_backup_device_time").cloned().unwrap_or_else(|| "23:00".to_string()),
        auto_backup_keep_count: map.get("auto_backup_keep_count").cloned().unwrap_or_else(|| "10".to_string()),
    }))
}

async fn update_settings(
    State(state): State<AppState>,
    admin: AdminUser,
    Json(req): Json<AppSettingsDto>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    if chrono::NaiveTime::parse_from_str(req.split_time.trim(), "%H:%M").is_err() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Mốc giờ chia Vào/Ra phải đúng định dạng HH:MM (ví dụ 12:00)" })),
        ));
    }
    if req.device_idle_timeout_minutes.trim().parse::<u64>().is_err() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Thời gian tự đóng kết nối phải là số phút >= 0" })),
        ));
    }
    let page_limit = req.history_page_limit.trim().parse::<i64>().unwrap_or(15);
    if !(5..=200).contains(&page_limit) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Số dòng phân trang lịch sử phải từ 5 đến 200" })),
        ));
    }

    let pool = state.get_pool().await;
    let pairs = [
        ("split_time", req.split_time.trim()),
        ("company_name", req.company_name.trim()),
        ("auto_sync_enabled", req.auto_sync_enabled.trim()),
        ("auto_sync_mode", req.auto_sync_mode.trim()),
        ("auto_sync_interval_minutes", req.auto_sync_interval_minutes.trim()),
        ("auto_sync_fixed_times", req.auto_sync_fixed_times.trim()),
        ("device_idle_timeout_minutes", req.device_idle_timeout_minutes.trim()),
        ("history_page_limit", req.history_page_limit.trim()),
        ("auto_backup_device_enabled", req.auto_backup_device_enabled.trim()),
        ("auto_backup_device_time", req.auto_backup_device_time.trim()),
        ("auto_backup_keep_count", req.auto_backup_keep_count.trim()),
    ];

    for (k, v) in &pairs {
        sqlx::query(
            "INSERT INTO settings (key, value, updated_at) VALUES (?, ?, datetime('now', 'localtime'))
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = datetime('now', 'localtime')",
        )
        .bind(*k)
        .bind(*v)
        .execute(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
    }

    let mut summary = Vec::new();
    for (k, v) in &pairs {
        summary.push(format!("{}={}", k, v));
    }
    record_audit(&pool, &admin.0.username, "Cập nhật cài đặt", "settings", &summary.join(", ")).await;
    Ok(Json(serde_json::json!({ "message": "Đã lưu cài đặt" })))
}

async fn download_db_backup(
    State(state): State<AppState>,
    admin: AdminUser,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let cfg = AppConfig::load_or_create(&AppConfig::config_file_path())
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    let bytes = tokio::fs::read(&cfg.db_path)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": format!("Không đọc được file DB: {}", e) }))))?;

    let filename = format!(
        "attendance_backup_{}.db",
        chrono::Local::now().format("%Y%m%d_%H%M%S")
    );
    let pool = state.get_pool().await;
    record_audit(&pool, &admin.0.username, "Tải sao lưu CSDL (.db)", "database", &filename).await;
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}\"", filename)),
        ],
        bytes,
    ))
}
