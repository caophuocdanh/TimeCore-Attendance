use crate::auth::{AdminUser, AuthUser};
use crate::routes::audit::record_audit;
use crate::state::AppState;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, put},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Serialize, FromRow)]
pub struct DepartmentDto {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub is_default: i64,
    pub employee_count: i64,
    pub created_at: String,
}

pub async fn get_default_department(pool: &sqlx::SqlitePool) -> Option<(i64, String)> {
    sqlx::query_as::<_, (i64, String)>(
        "SELECT id, name FROM departments WHERE is_default = 1 OR name = 'Mặc định' ORDER BY is_default DESC, id ASC LIMIT 1",
    )
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
}

#[derive(Deserialize)]
pub struct DepartmentUpsertRequest {
    pub name: String,
    pub description: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/departments", get(list_departments).post(create_department))
        .route("/api/departments/:id", put(update_department).delete(delete_department))
}

async fn list_departments(
    State(state): State<AppState>,
    _auth: AuthUser,
) -> Result<Json<Vec<DepartmentDto>>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let rows = sqlx::query_as::<_, DepartmentDto>(
        "SELECT d.id, d.name, d.description, d.is_default,
                (SELECT COUNT(*) FROM employees e WHERE e.is_deleted = 0 AND (e.department_id = d.id OR (e.department_id IS NULL AND e.department = d.name))) AS employee_count,
                d.created_at
         FROM departments d
         ORDER BY d.is_default DESC, d.name ASC",
    )
    .fetch_all(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    Ok(Json(rows))
}

async fn create_department(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<DepartmentUpsertRequest>,
) -> Result<Json<DepartmentDto>, (StatusCode, Json<serde_json::Value>)> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Tên phòng ban không được để trống" })),
        ));
    }
    let pool = state.get_pool().await;
    let res = sqlx::query("INSERT INTO departments (name, description) VALUES (?, ?)")
        .bind(name)
        .bind(req.description.unwrap_or_default().trim())
        .execute(&pool)
        .await
        .map_err(|_| (StatusCode::CONFLICT, Json(serde_json::json!({ "error": "Tên phòng ban đã tồn tại" }))))?;

    record_audit(&pool, &auth.username, "Thêm phòng ban", name, "").await;

    let row = sqlx::query_as::<_, DepartmentDto>(
        "SELECT id, name, description, is_default, 0 AS employee_count, created_at FROM departments WHERE id = ?",
    )
    .bind(res.last_insert_rowid())
    .fetch_one(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    Ok(Json(row))
}

async fn update_department(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<i64>,
    Json(req): Json<DepartmentUpsertRequest>,
) -> Result<Json<DepartmentDto>, (StatusCode, Json<serde_json::Value>)> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Tên phòng ban không được để trống" })),
        ));
    }
    let pool = state.get_pool().await;
    let _existing = sqlx::query_as::<_, (String, i64)>("SELECT name, is_default FROM departments WHERE id = ?")
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "Không tìm thấy phòng ban" }))))?;

    sqlx::query("UPDATE departments SET name = ?, description = ? WHERE id = ?")
        .bind(name)
        .bind(req.description.unwrap_or_default().trim())
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| (StatusCode::CONFLICT, Json(serde_json::json!({ "error": e.to_string() }))))?;

    // Đồng bộ tên phòng ban text trên employees đang gắn department_id
    let _ = sqlx::query("UPDATE employees SET department = ? WHERE department_id = ?")
        .bind(name)
        .bind(id)
        .execute(&pool)
        .await;

    record_audit(&pool, &auth.username, "Sửa phòng ban", name, "").await;

    let row = sqlx::query_as::<_, DepartmentDto>(
        "SELECT d.id, d.name, d.description, d.is_default,
                (SELECT COUNT(*) FROM employees e WHERE e.is_deleted = 0 AND e.department_id = d.id) AS employee_count,
                d.created_at
         FROM departments d WHERE d.id = ?",
    )
    .bind(id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?
    .ok_or_else(|| (StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "Không tìm thấy phòng ban" }))))?;

    Ok(Json(row))
}

async fn delete_department(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let dept = sqlx::query_as::<_, (String, i64)>("SELECT name, is_default FROM departments WHERE id = ?")
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "Không tìm thấy phòng ban" }))))?;

    if dept.1 == 1 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Không thể xóa phòng ban mặc định" })),
        ));
    }

    let (active_count,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM employees WHERE department_id = ? AND is_deleted = 0")
            .bind(id)
            .fetch_one(&pool)
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    if active_count > 0 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": format!(
                    "Không thể xóa phòng ban \"{}\" vì còn {} nhân viên đang hoạt động. Vui lòng chuyển nhân viên sang phòng ban khác trước.",
                    dept.0, active_count
                )
            })),
        ));
    }

    if let Some((def_id, def_name)) = get_default_department(&pool).await {
        let _ = sqlx::query("UPDATE employees SET department_id = ?, department = ? WHERE department_id = ?")
            .bind(def_id)
            .bind(&def_name)
            .bind(id)
            .execute(&pool)
            .await;
    }

    sqlx::query("DELETE FROM departments WHERE id = ?")
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    record_audit(&pool, &admin.0.username, "Xóa phòng ban", &dept.0, "").await;
    Ok(Json(serde_json::json!({ "message": "Đã xóa phòng ban" })))
}
