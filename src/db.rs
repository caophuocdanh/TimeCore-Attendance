use anyhow::{Context, Result};
use argon2::{
    password_hash::{rand_core::OsRng, PasswordHasher, SaltString},
    Argon2,
};
use sqlx::{
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
    SqlitePool,
};
use std::path::Path;
use std::str::FromStr;

pub async fn init_db(db_path: &str) -> Result<SqlitePool> {
    if db_path != ":memory:" {
        let path = Path::new(db_path);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("Không thể tạo thư mục cho DB: {:?}", parent))?;
            }
        }
    }

    let opts = SqliteConnectOptions::from_str(&format!("sqlite://{}", db_path))?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(10)
        .connect_with(opts)
        .await
        .with_context(|| format!("Không thể kết nối SQLite: {}", db_path))?;

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .context("Lỗi chạy SQLite migration")?;

    ensure_default_admin(&pool).await?;
    backfill_employee_ascii_names(&pool).await?;
    Ok(pool)
}

async fn backfill_employee_ascii_names(pool: &SqlitePool) -> Result<()> {
    let rows: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, full_name FROM employees WHERE full_name_ascii = ''")
            .fetch_all(pool)
            .await
            .unwrap_or_default();
    for (id, name) in rows {
        let ascii = crate::routes::employees::to_vietnamese_ascii(&name);
        let _ = sqlx::query("UPDATE employees SET full_name_ascii = ? WHERE id = ?")
            .bind(ascii)
            .bind(id)
            .execute(pool)
            .await;
    }
    Ok(())
}

pub fn hash_password(password: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| anyhow::anyhow!("Lỗi hash mật khẩu: {}", e))?;
    Ok(hash.to_string())
}

async fn ensure_default_admin(pool: &SqlitePool) -> Result<()> {
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users WHERE username = 'admin'")
        .fetch_one(pool)
        .await?;
    if count.0 == 0 {
        let default_hash = hash_password("admin123")?;
        sqlx::query(
            "INSERT INTO users (username, password_hash, full_name, role, is_active) VALUES ('admin', ?, 'Quản trị viên', 'admin', 1)",
        )
        .bind(default_hash)
        .execute(pool)
        .await?;
    }
    Ok(())
}

pub async fn update_admin_password(pool: &SqlitePool, new_password: &str) -> Result<()> {
    let new_hash = hash_password(new_password)?;
    let result = sqlx::query("UPDATE users SET password_hash = ? WHERE username = 'admin'")
        .bind(&new_hash)
        .execute(pool)
        .await?;
    if result.rows_affected() == 0 {
        sqlx::query(
            "INSERT INTO users (username, password_hash, full_name, role, is_active) VALUES ('admin', ?, 'Quản trị viên', 'admin', 1)",
        )
        .bind(&new_hash)
        .execute(pool)
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_init_db_and_default_settings() {
        let pool = init_db(":memory:").await.expect("Khởi tạo DB thất bại");

        let admin_count: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM users WHERE username = 'admin' AND role = 'admin'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(admin_count.0, 1);

        let split_time: (String,) =
            sqlx::query_as("SELECT value FROM settings WHERE key = 'split_time'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(split_time.0, "12:00");

        let idle_timeout: (String,) =
            sqlx::query_as("SELECT value FROM settings WHERE key = 'device_idle_timeout_minutes'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(idle_timeout.0, "5");
    }

    #[test]
    fn test_app_version_format() {
        let v = crate::app_config::APP_VERSION;
        // Định dạng yy.mmdd.hhMM -> độ dài 12 ký tự, có 2 dấu chấm
        assert_eq!(v.len(), 12, "Version không đúng định dạng yy.mmdd.hhMM: {}", v);
        let parts: Vec<&str> = v.split('.').collect();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0].len(), 2);
        assert_eq!(parts[1].len(), 4);
        assert_eq!(parts[2].len(), 4);
    }
}
