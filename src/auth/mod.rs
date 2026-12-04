use crate::db::hash_password;
use crate::state::AppState;
use argon2::{
    password_hash::{PasswordHash, PasswordVerifier},
    Argon2,
};
use axum::{
    async_trait,
    extract::{FromRequestParts, Path, State},
    http::{request::Parts, StatusCode},
    routing::{get, post, put},
    Json, Router,
};
use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Claims {
    pub sub: i64,
    pub username: String,
    pub role: String,
    pub exp: usize,
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: i64,
    pub username: String,
    pub role: String,
}

#[derive(Debug, Clone)]
pub struct AdminUser(pub AuthUser);

pub fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed_hash) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .is_ok()
}

pub fn create_jwt(user_id: i64, username: &str, role: &str, secret: &str) -> Result<String, StatusCode> {
    let expiration = Utc::now()
        .checked_add_signed(Duration::days(7))
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?
        .timestamp() as usize;
    let claims = Claims {
        sub: user_id,
        username: username.to_string(),
        role: role.to_string(),
        exp: expiration,
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

#[async_trait]
impl FromRequestParts<AppState> for AuthUser {
    type Rejection = (StatusCode, Json<serde_json::Value>);

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let mut token_opt = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer "))
            .map(|s| s.to_string());

        if token_opt.is_none() {
            if let Some(query) = parts.uri.query() {
                for pair in query.split('&') {
                    if let Some((k, v)) = pair.split_once('=') {
                        if k == "token" && !v.is_empty() {
                            token_opt = Some(v.to_string());
                            break;
                        }
                    }
                }
            }
        }

        let token = token_opt.ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "Chưa đăng nhập" })),
            )
        })?;

        let decoded = decode::<Claims>(
            &token,
            &DecodingKey::from_secret(state.jwt_secret.as_bytes()),
            &Validation::default(),
        )
        .map_err(|_| {
            (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "Phiên đăng nhập không hợp lệ hoặc đã hết hạn" })),
            )
        })?;

        Ok(AuthUser {
            id: decoded.claims.sub,
            username: decoded.claims.username,
            role: decoded.claims.role,
        })
    }
}

#[async_trait]
impl FromRequestParts<AppState> for AdminUser {
    type Rejection = (StatusCode, Json<serde_json::Value>);

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        if user.role != "admin" {
            return Err((
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "error": "Chỉ tài khoản Quản trị (admin) mới có quyền thực hiện" })),
            ));
        }
        Ok(AdminUser(user))
    }
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub user: UserInfo,
}

#[derive(Serialize, FromRow)]
pub struct UserInfo {
    pub id: i64,
    pub username: String,
    pub full_name: String,
    pub role: String,
    pub is_active: i64,
    pub created_at: String,
}

#[derive(FromRow)]
struct UserRow {
    id: i64,
    username: String,
    password_hash: String,
    full_name: String,
    role: String,
    is_active: i64,
    created_at: String,
}

#[derive(Deserialize)]
pub struct ChangePasswordRequest {
    pub old_password: String,
    pub new_password: String,
}

#[derive(Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub full_name: String,
    #[serde(default)]
    pub role: String,
}

#[derive(Deserialize)]
pub struct UpdateUserRequest {
    pub full_name: Option<String>,
    pub role: Option<String>,
    pub is_active: Option<i64>,
    pub password: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/auth/login", post(login))
        .route("/api/auth/me", get(me))
        .route("/api/auth/change-password", post(change_password))
        .route("/api/users", get(list_users).post(create_user))
        .route("/api/users/:id", put(update_user).delete(delete_user))
}

async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let user = sqlx::query_as::<_, UserRow>(
        "SELECT id, username, password_hash, full_name, role, is_active, created_at FROM users WHERE username = ?",
    )
    .bind(req.username.trim())
    .fetch_optional(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    let Some(user) = user else {
        crate::routes::audit::record_audit(
            &pool,
            req.username.trim(),
            "Đăng nhập thất bại",
            "auth",
            "Sai tên đăng nhập hoặc mật khẩu",
        )
        .await;
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sai tên đăng nhập hoặc mật khẩu" })),
        ));
    };

    if user.is_active == 0 {
        crate::routes::audit::record_audit(
            &pool,
            &user.username,
            "Đăng nhập thất bại",
            &user.role,
            "Tài khoản đã bị khóa",
        )
        .await;
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Tài khoản đã bị khóa" })),
        ));
    }

    if !verify_password(&req.password, &user.password_hash) {
        crate::routes::audit::record_audit(
            &pool,
            &user.username,
            "Đăng nhập thất bại",
            &user.role,
            "Sai mật khẩu",
        )
        .await;
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sai tên đăng nhập hoặc mật khẩu" })),
        ));
    }

    let token = create_jwt(user.id, &user.username, &user.role, &state.jwt_secret)
        .map_err(|s| (s, Json(serde_json::json!({ "error": "Lỗi tạo token" }))))?;

    let login_time = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    crate::routes::audit::record_audit(
        &pool,
        &user.username,
        "Đăng nhập hệ thống",
        &user.role,
        &format!("Đăng nhập lúc {}", login_time),
    )
    .await;

    Ok(Json(LoginResponse {
        token,
        user: UserInfo {
            id: user.id,
            username: user.username,
            full_name: user.full_name,
            role: user.role,
            is_active: user.is_active,
            created_at: user.created_at,
        },
    }))
}

async fn me(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<UserInfo>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let user = sqlx::query_as::<_, UserInfo>(
        "SELECT id, username, full_name, role, is_active, created_at FROM users WHERE id = ?",
    )
    .bind(auth.id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?
    .ok_or_else(|| (StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "Không tìm thấy tài khoản" }))))?;

    Ok(Json(user))
}

async fn change_password(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<ChangePasswordRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    if req.new_password.len() < 4 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Mật khẩu mới tối thiểu 4 ký tự" })),
        ));
    }

    let pool = state.get_pool().await;
    let current: (String,) = sqlx::query_as("SELECT password_hash FROM users WHERE id = ?")
        .bind(auth.id)
        .fetch_one(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    if !verify_password(&req.old_password, &current.0) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Mật khẩu cũ không đúng" })),
        ));
    }

    let new_hash = hash_password(&req.new_password)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
        .bind(new_hash)
        .bind(auth.id)
        .execute(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    crate::routes::audit::record_audit(
        &pool,
        &auth.username,
        "Đổi mật khẩu cá nhân",
        &auth.username,
        "Thành công",
    )
    .await;

    Ok(Json(serde_json::json!({ "message": "Đổi mật khẩu thành công" })))
}

async fn list_users(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<Vec<UserInfo>>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let users = sqlx::query_as::<_, UserInfo>(
        "SELECT id, username, full_name, role, is_active, created_at FROM users ORDER BY id ASC",
    )
    .fetch_all(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    Ok(Json(users))
}

async fn create_user(
    State(state): State<AppState>,
    admin: AdminUser,
    Json(req): Json<CreateUserRequest>,
) -> Result<Json<UserInfo>, (StatusCode, Json<serde_json::Value>)> {
    let username = req.username.trim().to_string();
    if username.is_empty() || username.contains(char::is_whitespace) || req.password.len() < 4 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Tên đăng nhập không được trống/có khoảng trắng và mật khẩu tối thiểu 4 ký tự" })),
        ));
    }
    let role = if req.role.trim() == "admin" { "admin" } else { "user" };
    let hash = hash_password(&req.password)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    let pool = state.get_pool().await;
    let exists: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM users WHERE LOWER(username) = LOWER(?) LIMIT 1")
            .bind(&username)
            .fetch_optional(&pool)
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
    if exists.is_some() {
        return Err((
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "error": "Tên đăng nhập đã tồn tại" })),
        ));
    }

    let res = sqlx::query(
        "INSERT INTO users (username, password_hash, full_name, role, is_active) VALUES (?, ?, ?, ?, 1)",
    )
    .bind(&username)
    .bind(&hash)
    .bind(req.full_name.trim())
    .bind(role)
    .execute(&pool)
    .await
    .map_err(|e| {
        let msg = e.to_string();
        if msg.contains("UNIQUE") {
            (StatusCode::CONFLICT, Json(serde_json::json!({ "error": "Tên đăng nhập đã tồn tại" })))
        } else {
            (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": msg })))
        }
    })?;

    crate::routes::audit::record_audit(&pool, &admin.0.username, "Thêm tài khoản", &username, role).await;

    let user = sqlx::query_as::<_, UserInfo>(
        "SELECT id, username, full_name, role, is_active, created_at FROM users WHERE id = ?",
    )
    .bind(res.last_insert_rowid())
    .fetch_one(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    Ok(Json(user))
}

async fn update_user(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<i64>,
    Json(req): Json<UpdateUserRequest>,
) -> Result<Json<UserInfo>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let mut changes = Vec::new();

    if let Some(full_name) = &req.full_name {
        sqlx::query("UPDATE users SET full_name = ? WHERE id = ?")
            .bind(full_name.trim())
            .bind(id)
            .execute(&pool)
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
        changes.push(format!("Họ tên: {}", full_name.trim()));
    }
    if let Some(role) = &req.role {
        let r = if role == "admin" { "admin" } else { "user" };
        sqlx::query("UPDATE users SET role = ? WHERE id = ?")
            .bind(r)
            .bind(id)
            .execute(&pool)
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
        changes.push(format!("Quyền: {}", r));
    }
    if let Some(is_active) = req.is_active {
        let act = if is_active != 0 { 1 } else { 0 };
        sqlx::query("UPDATE users SET is_active = ? WHERE id = ?")
            .bind(act)
            .bind(id)
            .execute(&pool)
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
        changes.push(format!("Trạng thái: {}", if act == 1 { "Hoạt động" } else { "Khóa" }));
    }
    if let Some(pass) = &req.password {
        if !pass.is_empty() {
            let hash = hash_password(pass)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
            sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
                .bind(hash)
                .bind(id)
                .execute(&pool)
                .await
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
            changes.push("Đổi mật khẩu".to_string());
        }
    }

    let user = sqlx::query_as::<_, UserInfo>(
        "SELECT id, username, full_name, role, is_active, created_at FROM users WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?
    .ok_or_else(|| (StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "Không tìm thấy tài khoản" }))))?;

    crate::routes::audit::record_audit(
        &pool,
        &admin.0.username,
        "Sửa tài khoản",
        &user.username,
        &changes.join(", "),
    )
    .await;

    Ok(Json(user))
}

async fn delete_user(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    if admin.0.id == id {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Không thể xóa chính tài khoản đang đăng nhập" })),
        ));
    }
    let pool = state.get_pool().await;
    let target_username: Option<(String,)> =
        sqlx::query_as("SELECT username FROM users WHERE id = ?")
            .bind(id)
            .fetch_optional(&pool)
            .await
            .ok()
            .flatten();
    sqlx::query("DELETE FROM users WHERE id = ? AND username != 'admin'")
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    crate::routes::audit::record_audit(
        &pool,
        &admin.0.username,
        "Xóa tài khoản",
        target_username.as_ref().map(|x| x.0.as_str()).unwrap_or("user"),
        &format!("ID {}", id),
    )
    .await;

    Ok(Json(serde_json::json!({ "message": "Đã xóa tài khoản" })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_db;
    use axum::{body::Body, http::Request};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[tokio::test]
    async fn test_auth_login_me_and_change_password() {
        let pool = init_db(":memory:").await.unwrap();
        let state = AppState::new(pool, "test_secret_key".to_string());
        let app = router().with_state(state);

        // 1. Gọi /api/auth/me khi chưa đăng nhập -> 401
        let resp = app
            .clone()
            .oneshot(Request::builder().uri("/api/auth/me").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

        // 2. Đăng nhập admin mặc định
        let login_body = serde_json::json!({ "username": "admin", "password": "admin123" }).to_string();
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(login_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let token = json["token"].as_str().unwrap().to_string();

        // 3. Gọi /api/auth/me với token
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/me")
                    .header("authorization", format!("Bearer {}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 4. Đổi mật khẩu admin
        let change_body =
            serde_json::json!({ "old_password": "admin123", "new_password": "newpass123" }).to_string();
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/change-password")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {}", token))
                    .body(Body::from(change_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }
}
