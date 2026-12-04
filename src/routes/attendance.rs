use crate::auth::{AdminUser, AuthUser};
use crate::routes::audit::{get_history_page_limit, record_audit, PaginatedResponse};
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, put},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Serialize, FromRow)]
pub struct AttendanceLogDto {
    pub id: i64,
    pub emp_code: String,
    pub full_name: String,
    pub department: String,
    pub device_id: Option<i64>,
    pub device_name: String,
    pub punch_time: String,
    pub verify_mode: String,
    pub is_manual: i64,
    pub note: String,
}

#[derive(Deserialize)]
pub struct AttendanceQuery {
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub emp_code: Option<String>,
    pub page: Option<i64>,
}

#[derive(Deserialize)]
pub struct ManualLogRequest {
    pub emp_code: String,
    pub punch_time: String, // YYYY-MM-DD HH:MM:SS hoặc YYYY-MM-DD HH:MM
    pub note: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/attendance/logs", get(list_logs).post(create_manual_log))
        .route("/api/attendance/logs/:id", put(update_manual_log).delete(delete_log))
}

fn normalize_punch_time(input: &str) -> Result<String, (StatusCode, Json<serde_json::Value>)> {
    let s = input.trim().replace('T', " ");
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(&s, "%Y-%m-%d %H:%M:%S") {
        return Ok(dt.format("%Y-%m-%d %H:%M:%S").to_string());
    }
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(&s, "%Y-%m-%d %H:%M") {
        return Ok(dt.format("%Y-%m-%d %H:%M:%S").to_string());
    }
    Err((
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({ "error": "Thời gian chấm công phải theo định dạng YYYY-MM-DD HH:MM:SS" })),
    ))
}

async fn list_logs(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(q): Query<AttendanceQuery>,
) -> Result<Json<PaginatedResponse<AttendanceLogDto>>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let from_dt = q
        .from_date
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("{} 00:00:00", s.trim()))
        .unwrap_or_else(|| "1900-01-01 00:00:00".to_string());
    let to_dt = q
        .to_date
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("{} 23:59:59", s.trim()))
        .unwrap_or_else(|| "2999-12-31 23:59:59".to_string());
    let emp_filter = q.emp_code.unwrap_or_default().trim().to_string();

    let page_size = get_history_page_limit(&pool).await;
    let page = q.page.unwrap_or(1).max(1);
    let offset = (page - 1) * page_size;

    let total: (i64,) = sqlx::query_as(
        "SELECT COUNT(*)
         FROM attendance_logs l
         LEFT JOIN employees e ON e.emp_code = l.emp_code
         WHERE l.punch_time >= ? AND l.punch_time <= ?
           AND (? = '' OR l.emp_code = ? OR e.full_name LIKE '%' || ? || '%')",
    )
    .bind(&from_dt)
    .bind(&to_dt)
    .bind(&emp_filter)
    .bind(&emp_filter)
    .bind(&emp_filter)
    .fetch_one(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    let items = sqlx::query_as::<_, AttendanceLogDto>(
        "SELECT l.id, l.emp_code,
                COALESCE(e.full_name, l.emp_code) AS full_name,
                COALESCE(dpt.name, e.department, '') AS department,
                l.device_id,
                COALESCE(d.name, 'Nhập tay') AS device_name,
                l.punch_time, l.verify_mode, l.is_manual, l.note
         FROM attendance_logs l
         LEFT JOIN employees e ON e.emp_code = l.emp_code
         LEFT JOIN departments dpt ON dpt.id = e.department_id
         LEFT JOIN devices d ON d.id = l.device_id
         WHERE l.punch_time >= ? AND l.punch_time <= ?
           AND (? = '' OR l.emp_code = ? OR e.full_name LIKE '%' || ? || '%')
         ORDER BY l.punch_time DESC
         LIMIT ? OFFSET ?",
    )
    .bind(&from_dt)
    .bind(&to_dt)
    .bind(&emp_filter)
    .bind(&emp_filter)
    .bind(&emp_filter)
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

async fn create_manual_log(
    State(state): State<AppState>,
    admin: AdminUser,
    Json(req): Json<ManualLogRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let emp_code = req.emp_code.trim();
    if emp_code.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Mã nhân viên không được trống" })),
        ));
    }
    let punch_time = normalize_punch_time(&req.punch_time)?;
    let note = req.note.unwrap_or_default().trim().to_string();
    let pool = state.get_pool().await;

    sqlx::query(
        "INSERT INTO attendance_logs (emp_code, device_id, punch_time, verify_mode, is_manual, note)
         VALUES (?, NULL, ?, 'Thủ công', 1, ?)",
    )
    .bind(emp_code)
    .bind(&punch_time)
    .bind(&note)
    .execute(&pool)
    .await
    .map_err(|_| {
        (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "error": "Đã tồn tại bản ghi chấm công tại thời điểm này" })),
        )
    })?;

    record_audit(&pool, &admin.0.username, "Thêm công thủ công", emp_code, &format!("{} ({})", punch_time, note)).await;
    Ok(Json(serde_json::json!({ "message": "Đã thêm dữ liệu chấm công thủ công" })))
}

async fn update_manual_log(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<i64>,
    Json(req): Json<ManualLogRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let punch_time = normalize_punch_time(&req.punch_time)?;
    let note = req.note.unwrap_or_default().trim().to_string();
    let pool = state.get_pool().await;

    sqlx::query("UPDATE attendance_logs SET punch_time = ?, note = ?, is_manual = 1 WHERE id = ?")
        .bind(&punch_time)
        .bind(&note)
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| (StatusCode::CONFLICT, Json(serde_json::json!({ "error": e.to_string() }))))?;

    record_audit(&pool, &admin.0.username, "Sửa công thủ công", &format!("Log #{}", id), &punch_time).await;
    Ok(Json(serde_json::json!({ "message": "Đã cập nhật dữ liệu công" })))
}

async fn delete_log(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    sqlx::query("DELETE FROM attendance_logs WHERE id = ?")
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    record_audit(&pool, &admin.0.username, "Xóa công", &format!("Log #{}", id), "").await;
    Ok(Json(serde_json::json!({ "message": "Đã xóa dữ liệu công" })))
}
