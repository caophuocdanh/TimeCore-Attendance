use crate::auth::{AdminUser, AuthUser};
use crate::routes::audit::record_audit;
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::IntoResponse,
    routing::{get, put},
    Json, Router,
};
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

pub fn to_vietnamese_ascii(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ấ' | 'ầ' | 'ẩ' | 'ẫ' | 'ậ' => 'a',
            'Á' | 'À' | 'Ả' | 'Ã' | 'Ạ' | 'Ă' | 'Ắ' | 'Ằ' | 'Ẳ' | 'Ẵ' | 'Ặ' | 'Â' | 'Ấ' | 'Ầ' | 'Ẩ' | 'Ẫ' | 'Ậ' => 'A',
            'đ' => 'd',
            'Đ' => 'D',
            'é' | 'è' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ế' | 'ề' | 'ể' | 'ễ' | 'ệ' => 'e',
            'É' | 'È' | 'Ẻ' | 'Ẽ' | 'Ẹ' | 'Ê' | 'Ế' | 'Ề' | 'Ể' | 'Ễ' | 'Ệ' => 'E',
            'í' | 'ì' | 'ỉ' | 'ĩ' | 'ị' => 'i',
            'Í' | 'Ì' | 'Ỉ' | 'Ĩ' | 'Ị' => 'I',
            'ó' | 'ò' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ớ' | 'ờ' | 'ở' | 'ỡ' | 'ợ' => 'o',
            'Ó' | 'Ò' | 'Ỏ' | 'Õ' | 'Ọ' | 'Ô' | 'Ố' | 'Ồ' | 'Ổ' | 'Ỗ' | 'Ộ' | 'Ơ' | 'Ớ' | 'Ờ' | 'Ở' | 'Ỡ' | 'Ợ' => 'O',
            'ú' | 'ù' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự' => 'u',
            'Ú' | 'Ù' | 'Ủ' | 'Ũ' | 'Ụ' | 'Ư' | 'Ứ' | 'Ừ' | 'Ử' | 'Ữ' | 'Ự' => 'U',
            'ý' | 'ỳ' | 'ỷ' | 'ỹ' | 'ỵ' => 'y',
            'Ý' | 'Ỳ' | 'Ỷ' | 'Ỹ' | 'Ỵ' => 'Y',
            _ => c,
        })
        .collect()
}

#[derive(Serialize, FromRow)]
pub struct EmployeeRow {
    pub id: i64,
    pub emp_code: String,
    pub full_name: String,
    pub full_name_ascii: String,
    pub department: String,
    pub department_id: Option<i64>,
    pub position: String,
    pub status: String,
    pub device_privilege: i64,
    pub card_number: String,
    pub device_password: String,
    pub photo_base64: String,
    pub fingerprint_count: i64,
    pub is_deleted: i64,
    pub deleted_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Serialize)]
pub struct EmployeeDto {
    pub id: i64,
    pub emp_code: String,
    pub full_name: String,
    pub full_name_ascii: String,
    pub department: String,
    pub department_id: Option<i64>,
    pub position: String,
    pub status: String,
    pub device_privilege: i64,
    pub card_number: String,
    /// Chỉ tài khoản admin mới nhận được mật khẩu chấm công thật; user nhận null
    pub device_password: Option<String>,
    pub photo_base64: String,
    pub fingerprint_count: i64,
    pub is_deleted: i64,
    pub deleted_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl EmployeeRow {
    fn into_dto(self, is_admin: bool) -> EmployeeDto {
        EmployeeDto {
            id: self.id,
            emp_code: self.emp_code,
            full_name: self.full_name,
            full_name_ascii: self.full_name_ascii,
            department: self.department,
            department_id: self.department_id,
            position: self.position,
            status: self.status,
            device_privilege: self.device_privilege,
            card_number: self.card_number,
            device_password: if is_admin { Some(self.device_password) } else { None },
            photo_base64: self.photo_base64,
            fingerprint_count: self.fingerprint_count,
            is_deleted: self.is_deleted,
            deleted_at: self.deleted_at,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

#[derive(Deserialize)]
pub struct EmployeeQuery {
    pub q: Option<String>,
    pub department: Option<String>,
    pub status: Option<String>,
    pub deleted: Option<i64>,
}

#[derive(Deserialize)]
pub struct EmployeeUpsertRequest {
    pub emp_code: Option<String>,
    pub full_name: String,
    pub full_name_ascii: Option<String>,
    pub department_id: Option<i64>,
    pub department: Option<String>,
    pub position: Option<String>,
    pub status: Option<String>,
    pub device_privilege: Option<i64>,
    pub card_number: Option<String>,
    pub device_password: Option<String>,
}

#[derive(Serialize)]
pub struct EmployeeBiometricsDto {
    pub emp_code: String,
    pub full_name: String,
    pub device_privilege: i64,
    pub card_number: String,
    pub device_password: Option<String>,
    pub photo_base64: String,
    pub finger_indices: Vec<i64>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/employees", get(list_employees).post(create_employee))
        .route("/api/employees/export", get(export_employees_excel))
        .route("/api/employees/:id", put(update_employee).delete(delete_employee))
        .route("/api/employees/:id/restore", axum::routing::post(restore_employee))
        .route("/api/employees/:id/permanent", axum::routing::delete(permanent_delete_employee))
        .route("/api/employees/:id/biometrics", get(get_employee_biometrics))
}

async fn export_employees_excel(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let rows = sqlx::query_as::<_, EmployeeRow>(
        "SELECT e.id, e.emp_code, e.full_name, e.full_name_ascii,
                COALESCE(d.name, e.department) AS department,
                e.department_id, e.position, e.status,
                e.device_privilege, e.card_number, e.device_password, e.photo_base64,
                (SELECT COUNT(*) FROM employee_fingerprints fp WHERE fp.emp_code = e.emp_code) AS fingerprint_count,
                e.is_deleted, e.deleted_at, e.created_at, e.updated_at
         FROM employees e
         LEFT JOIN departments d ON d.id = e.department_id
         WHERE e.is_deleted = 0
         ORDER BY e.emp_code ASC",
    )
    .fetch_all(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    ws.set_name("Danh sach nhan vien").ok();

    let header_fmt = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0x1D63B8))
        .set_font_color(Color::White)
        .set_align(FormatAlign::Center)
        .set_border(FormatBorder::Thin);
    let cell_fmt = Format::new().set_border(FormatBorder::Thin);

    let headers = ["Mã NV", "Họ và tên", "Phòng ban", "Chức vụ", "Quyền MCC", "Mã thẻ", "Số vân tay", "Trạng thái"];
    for (c, h) in headers.iter().enumerate() {
        ws.write_string_with_format(0, c as u16, *h, &header_fmt).ok();
        ws.set_column_width(c as u16, if c == 1 { 24.0 } else { 15.0 }).ok();
    }

    for (i, r) in rows.iter().enumerate() {
        let row_idx = (i + 1) as u32;
        let priv_txt = match r.device_privilege {
            14 => "Quản trị máy (Admin)",
            6 => "Quản lý",
            2 => "Đăng ký viên",
            _ => "Nhân viên",
        };
        let status_txt = if r.status == "active" { "Đang làm" } else { "Nghỉ việc" };
        ws.write_string_with_format(row_idx, 0, &r.emp_code, &cell_fmt).ok();
        ws.write_string_with_format(row_idx, 1, &r.full_name, &cell_fmt).ok();
        ws.write_string_with_format(row_idx, 2, &r.department, &cell_fmt).ok();
        ws.write_string_with_format(row_idx, 3, &r.position, &cell_fmt).ok();
        ws.write_string_with_format(row_idx, 4, priv_txt, &cell_fmt).ok();
        ws.write_string_with_format(row_idx, 5, &r.card_number, &cell_fmt).ok();
        ws.write_number_with_format(row_idx, 6, r.fingerprint_count as f64, &cell_fmt).ok();
        ws.write_string_with_format(row_idx, 7, status_txt, &cell_fmt).ok();
    }

    let bytes = wb
        .save_to_buffer()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    record_audit(
        &pool,
        &auth.username,
        "Xuất Excel nhân viên",
        "danh_sach_nhan_vien.xlsx",
        &format!("{} nhân viên", rows.len()),
    )
    .await;

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string()),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"danh_sach_nhan_vien.xlsx\"".to_string()),
        ],
        bytes,
    ))
}

async fn resolve_department_name(
    pool: &sqlx::SqlitePool,
    dept_id: Option<i64>,
    dept_name: Option<String>,
) -> (Option<i64>, String) {
    if let Some(id) = dept_id {
        if id > 0 {
            if let Ok(Some((name,))) =
                sqlx::query_as::<_, (String,)>("SELECT name FROM departments WHERE id = ?")
                    .bind(id)
                    .fetch_optional(pool)
                    .await
            {
                return (Some(id), name);
            }
        }
    }
    if let Some((def_id, def_name)) = crate::routes::departments::get_default_department(pool).await {
        return (Some(def_id), def_name);
    }
    (None, dept_name.unwrap_or_default().trim().to_string())
}

async fn fetch_employee_row(pool: &sqlx::SqlitePool, id: i64) -> Result<EmployeeRow, sqlx::Error> {
    sqlx::query_as::<_, EmployeeRow>(
        "SELECT e.id, e.emp_code, e.full_name, e.full_name_ascii,
                COALESCE(d.name, e.department) AS department,
                e.department_id, e.position, e.status,
                e.device_privilege, e.card_number, e.device_password, e.photo_base64,
                (SELECT COUNT(*) FROM employee_fingerprints fp WHERE fp.emp_code = e.emp_code) AS fingerprint_count,
                e.is_deleted, e.deleted_at, e.created_at, e.updated_at
         FROM employees e
         LEFT JOIN departments d ON d.id = e.department_id
         WHERE e.id = ?",
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

async fn list_employees(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<EmployeeQuery>,
) -> Result<Json<Vec<EmployeeDto>>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let q_like = query
        .q
        .as_deref()
        .map(|s| format!("%{}%", s.trim()))
        .unwrap_or_else(|| "%".to_string());
    let dept = query.department.unwrap_or_default();
    let status = query.status.unwrap_or_default();
    let is_deleted = if query.deleted.unwrap_or(0) != 0 { 1 } else { 0 };

    let rows = sqlx::query_as::<_, EmployeeRow>(
        "SELECT e.id, e.emp_code, e.full_name, e.full_name_ascii,
                COALESCE(d.name, e.department) AS department,
                e.department_id, e.position, e.status,
                e.device_privilege, e.card_number, e.device_password, e.photo_base64,
                (SELECT COUNT(*) FROM employee_fingerprints fp WHERE fp.emp_code = e.emp_code) AS fingerprint_count,
                e.is_deleted, e.deleted_at, e.created_at, e.updated_at
         FROM employees e
         LEFT JOIN departments d ON d.id = e.department_id
         WHERE e.is_deleted = ?
           AND (e.emp_code LIKE ? OR e.full_name LIKE ? OR e.full_name_ascii LIKE ?)
           AND (? = '' OR COALESCE(d.name, e.department) = ?)
           AND (? = '' OR e.status = ?)
         ORDER BY e.emp_code ASC",
    )
    .bind(is_deleted)
    .bind(&q_like)
    .bind(&q_like)
    .bind(&q_like)
    .bind(&dept)
    .bind(&dept)
    .bind(&status)
    .bind(&status)
    .fetch_all(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    let is_admin = auth.role == "admin";
    let dtos = rows.into_iter().map(|r| r.into_dto(is_admin)).collect();
    Ok(Json(dtos))
}

async fn get_employee_biometrics(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<i64>,
) -> Result<Json<EmployeeBiometricsDto>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let emp = fetch_employee_row(&pool, id)
        .await
        .map_err(|_| (StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "Không tìm thấy nhân viên" }))))?;

    let finger_indices: Vec<(i64,)> = sqlx::query_as(
        "SELECT finger_index FROM employee_fingerprints WHERE emp_code = ? ORDER BY finger_index ASC",
    )
    .bind(&emp.emp_code)
    .fetch_all(&pool)
    .await
    .unwrap_or_default();

    let is_admin = auth.role == "admin";
    Ok(Json(EmployeeBiometricsDto {
        emp_code: emp.emp_code,
        full_name: emp.full_name,
        device_privilege: emp.device_privilege,
        card_number: emp.card_number,
        device_password: if is_admin { Some(emp.device_password) } else { None },
        photo_base64: emp.photo_base64,
        finger_indices: finger_indices.into_iter().map(|x| x.0).collect(),
    }))
}

async fn create_employee(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<EmployeeUpsertRequest>,
) -> Result<Json<EmployeeDto>, (StatusCode, Json<serde_json::Value>)> {
    let emp_code = req.emp_code.as_deref().unwrap_or("").trim().to_string();
    let full_name = req.full_name.trim().to_string();
    if emp_code.is_empty() || full_name.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Mã nhân viên và Họ tên không được để trống" })),
        ));
    }
    let is_admin = auth.role == "admin";
    let status = if req.status.as_deref() == Some("inactive") { "inactive" } else { "active" };
    let full_name_ascii = req
        .full_name_ascii
        .as_deref()
        .map(|s| to_vietnamese_ascii(s.trim()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| to_vietnamese_ascii(&full_name));
    let pool = state.get_pool().await;
    let (dept_id, dept_name) = resolve_department_name(&pool, req.department_id, req.department).await;
    let dev_password = if is_admin {
        req.device_password.unwrap_or_default().trim().to_string()
    } else {
        String::new()
    };

    let dev_privilege = if is_admin {
        req.device_privilege.unwrap_or(0)
    } else {
        0
    };

    let res = sqlx::query(
        "INSERT INTO employees (emp_code, full_name, full_name_ascii, department, department_id, position, status, device_privilege, card_number, device_password)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&emp_code)
    .bind(&full_name)
    .bind(&full_name_ascii)
    .bind(&dept_name)
    .bind(dept_id)
    .bind(req.position.unwrap_or_default().trim())
    .bind(status)
    .bind(dev_privilege)
    .bind(req.card_number.unwrap_or_default().trim())
    .bind(&dev_password)
    .execute(&pool)
    .await
    .map_err(|_| {
        (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "error": "Mã nhân viên đã tồn tại" })),
        )
    })?;

    record_audit(&pool, &auth.username, "Thêm nhân viên", &emp_code, &full_name).await;
    let row = fetch_employee_row(&pool, res.last_insert_rowid())
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
    Ok(Json(row.into_dto(is_admin)))
}

async fn update_employee(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<i64>,
    Json(req): Json<EmployeeUpsertRequest>,
) -> Result<Json<EmployeeDto>, (StatusCode, Json<serde_json::Value>)> {
    let full_name = req.full_name.trim().to_string();
    if full_name.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Họ tên không được để trống" })),
        ));
    }

    let is_admin = auth.role == "admin";
    let pool = state.get_pool().await;
    let existing = fetch_employee_row(&pool, id)
        .await
        .map_err(|_| (StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "Không tìm thấy nhân viên" }))))?;

    // Khóa cứng không cho phép sửa emp_code (ID nhân viên)
    if let Some(sent_code) = &req.emp_code {
        if !sent_code.trim().is_empty() && sent_code.trim() != existing.emp_code {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Không được phép chỉnh sửa Mã chấm công (ID) của nhân viên" })),
            ));
        }
    }

    let status = if req.status.as_deref() == Some("inactive") { "inactive" } else { "active" };
    let (dept_id, dept_name) = resolve_department_name(&pool, req.department_id, req.department).await;
    let new_password = if is_admin {
        req.device_password.unwrap_or(existing.device_password)
    } else {
        existing.device_password
    };
    let new_ascii = req
        .full_name_ascii
        .as_deref()
        .map(|s| to_vietnamese_ascii(s.trim()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| to_vietnamese_ascii(&full_name));

    let new_privilege = if is_admin {
        req.device_privilege.unwrap_or(existing.device_privilege)
    } else {
        existing.device_privilege
    };

    sqlx::query(
        "UPDATE employees
         SET full_name = ?, full_name_ascii = ?, department = ?, department_id = ?, position = ?, status = ?,
             device_privilege = ?, card_number = ?, device_password = ?,
             updated_at = datetime('now', 'localtime')
         WHERE id = ?",
    )
    .bind(&full_name)
    .bind(&new_ascii)
    .bind(&dept_name)
    .bind(dept_id)
    .bind(req.position.unwrap_or_default().trim())
    .bind(status)
    .bind(new_privilege)
    .bind(req.card_number.unwrap_or(existing.card_number).trim())
    .bind(new_password.trim())
    .bind(id)
    .execute(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    record_audit(&pool, &auth.username, "Sửa nhân viên", &existing.emp_code, &full_name).await;
    let row = fetch_employee_row(&pool, id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
    Ok(Json(row.into_dto(is_admin)))
}

async fn delete_employee(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let emp = fetch_employee_row(&pool, id).await.ok();
    sqlx::query(
        "UPDATE employees SET is_deleted = 1, deleted_at = datetime('now', 'localtime'), updated_at = datetime('now', 'localtime') WHERE id = ?",
    )
    .bind(id)
    .execute(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    if let Some(e) = emp {
        record_audit(&pool, &admin.0.username, "Đưa NV vào danh sách đã xóa", &e.emp_code, &e.full_name).await;
    }
    Ok(Json(serde_json::json!({ "message": "Đã chuyển nhân viên vào danh sách đã xóa" })))
}

async fn restore_employee(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let emp = fetch_employee_row(&pool, id).await.ok();
    sqlx::query(
        "UPDATE employees SET is_deleted = 0, deleted_at = NULL, updated_at = datetime('now', 'localtime') WHERE id = ?",
    )
    .bind(id)
    .execute(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    if let Some(e) = emp {
        record_audit(&pool, &admin.0.username, "Khôi phục nhân viên", &e.emp_code, &e.full_name).await;
    }
    Ok(Json(serde_json::json!({ "message": "Đã khôi phục nhân viên" })))
}

async fn permanent_delete_employee(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let emp = fetch_employee_row(&pool, id).await.ok();
    sqlx::query("DELETE FROM employees WHERE id = ?")
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    if let Some(e) = emp {
        let _ = sqlx::query("DELETE FROM employee_fingerprints WHERE emp_code = ?")
            .bind(&e.emp_code)
            .execute(&pool)
            .await;
        record_audit(&pool, &admin.0.username, "Xóa vĩnh viễn NV", &e.emp_code, &e.full_name).await;
    }
    Ok(Json(serde_json::json!({ "message": "Đã xóa vĩnh viễn nhân viên" })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::create_jwt;
    use crate::db::init_db;
    use crate::routes::departments;
    use axum::{body::Body, http::Request};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[tokio::test]
    async fn test_rbac_user_vs_admin_and_lock_emp_code() {
        let pool = init_db(":memory:").await.unwrap();
        let secret = "test_secret".to_string();
        let state = AppState::new(pool.clone(), secret.clone());
        let app = Router::new()
            .merge(router())
            .merge(departments::router())
            .with_state(state);

        let admin_tok = create_jwt(1, "admin", "admin", &secret).unwrap();
        let user_tok = create_jwt(2, "ketoan", "user", &secret).unwrap();

        // 1. User tạo phòng ban -> 200 OK, nhưng xóa phòng ban -> 403 Forbidden
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/departments")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {}", user_tok))
                    .body(Body::from(r#"{"name":"Kinh doanh"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri("/api/departments/2")
                    .header("authorization", format!("Bearer {}", user_tok))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);

        // 1b. User tạo nhân viên có gửi device_privilege=14 -> bị ép về 0 và ẩn device_password
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/employees")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {}", user_tok))
                    .body(Body::from(
                        r#"{"emp_code":"202","full_name":"Nhân viên Tạo","device_password":"999","device_privilege":14}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let created_by_user: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(created_by_user["device_privilege"], 0);
        assert!(created_by_user["device_password"].is_null());

        // 2. Admin tạo nhân viên có mật khẩu MCC
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/employees")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {}", admin_tok))
                    .body(Body::from(
                        r#"{"emp_code":"201","full_name":"Lê Văn Test","device_password":"8899","device_privilege":14}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 3. User xem danh sách -> device_password phải là null
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/employees")
                    .header("authorization", format!("Bearer {}", user_tok))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let list: Vec<serde_json::Value> = serde_json::from_slice(&bytes).unwrap();
        assert!(list[0]["device_password"].is_null());

        // 4. Admin xem danh sách -> thấy device_password = "8899"
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/employees")
                    .header("authorization", format!("Bearer {}", admin_tok))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let list: Vec<serde_json::Value> = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(list[0]["device_password"], "8899");

        // 5. Admin cố tình đổi emp_code khi PUT -> 400 Bad Request
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/employees/1")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {}", admin_tok))
                    .body(Body::from(r#"{"emp_code":"999","full_name":"Lê Văn Test"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

        // 6. Kiểm tra chuyển đổi tên không dấu
        assert_eq!(to_vietnamese_ascii("Nguyễn Đặng Hoàng Anh"), "Nguyen Dang Hoang Anh");
        assert_eq!(list[0]["full_name_ascii"], "Le Van Test");

        // 7. Kiểm tra Soft Delete & Khôi phục nhân viên
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri("/api/employees/1")
                    .header("authorization", format!("Bearer {}", admin_tok))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/employees?deleted=1")
                    .header("authorization", format!("Bearer {}", admin_tok))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let del_list: Vec<serde_json::Value> = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(del_list.len(), 1);

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/employees/1/restore")
                    .header("authorization", format!("Bearer {}", admin_tok))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }
}
