use crate::auth::{AdminUser, AuthUser};
use crate::device_driver::manager::DeviceConnectionManager;
use crate::device_driver::{decode_zk_usb_user_and_fp, DeviceConfig};
use crate::routes::audit::{get_history_page_limit, record_audit, PageQuery, PaginatedResponse};
use crate::routes::devices::{get_device_by_id, DeviceDto, DEVICE_SELECT_COLS};
use crate::routes::settings::{get_idle_timeout_minutes, load_settings_map};
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::IntoResponse,
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};
use std::io::{Cursor, Read, Write};
use std::path::PathBuf;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

#[derive(Serialize, FromRow)]
pub struct DeviceBackupDto {
    pub id: i64,
    pub device_id: Option<i64>,
    pub device_name: String,
    pub driver_type: String,
    pub file_path: String,
    pub employee_count: i64,
    pub fingerprint_count: i64,
    pub triggered_by: String,
    pub created_at: String,
}

#[derive(Serialize, Deserialize)]
pub struct DeviceBackupManifest {
    pub device_name: String,
    pub driver_type: String,
    pub exported_at: String,
    pub employee_count: usize,
    pub fingerprint_count: usize,
    pub log_count: usize,
    pub files: Vec<String>,
}

#[derive(Deserialize)]
pub struct BackupSelectedRequest {
    pub device_ids: Option<Vec<i64>>,
}

#[derive(Deserialize)]
pub struct RestoreBackupRequest {
    pub target_device_id: i64,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/device-backups", get(list_backups))
        .route("/api/devices/:id/backup", post(backup_single_device))
        .route("/api/devices/backup-all", post(backup_all_or_selected_devices))
        .route("/api/device-backups/:id/restore", post(restore_backup))
        .route("/api/device-backups/:id/download", get(download_backup_file))
        .route("/api/device-backups/:id", delete(delete_backup))
}

fn backup_dir() -> PathBuf {
    PathBuf::from("backups").join("devices")
}

pub async fn backup_device_snapshot(
    pool: &SqlitePool,
    manager: &DeviceConnectionManager,
    dev: &DeviceDto,
    triggered_by: &str,
) -> anyhow::Result<DeviceBackupDto> {
    let timeout_mins = get_idle_timeout_minutes(pool).await;
    let cfg = DeviceConfig::from(dev);
    let raw = manager.fetch_raw_backup(&cfg, timeout_mins).await?;

    let emp_count = raw.employees.len();
    let fp_count: usize = raw.employees.iter().map(|e| e.fingerprints.len()).sum();

    let manifest = DeviceBackupManifest {
        device_name: dev.name.clone(),
        driver_type: dev.driver_type.clone(),
        exported_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        employee_count: emp_count,
        fingerprint_count: fp_count,
        log_count: raw.log_count,
        files: vec![
            "user.dat".to_string(),
            "template.fp10.1".to_string(),
            "1_attlog.dat".to_string(),
            "manifest.json".to_string(),
        ],
    };

    let mut zip_buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut zip_buf);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        zip.start_file("user.dat", opts)?;
        zip.write_all(&raw.user_dat)?;

        zip.start_file("template.fp10.1", opts)?;
        zip.write_all(&raw.template_fp)?;

        zip.start_file("1_attlog.dat", opts)?;
        zip.write_all(&raw.attlog_dat)?;

        zip.start_file("manifest.json", opts)?;
        zip.write_all(&serde_json::to_vec_pretty(&manifest)?)?;

        zip.finish()?;
    }

    let dir = backup_dir();
    tokio::fs::create_dir_all(&dir).await?;
    let filename = format!(
        "device_{}_{}.zip",
        dev.id,
        chrono::Local::now().format("%Y%m%d_%H%M%S")
    );
    let full_path = dir.join(&filename);
    tokio::fs::write(&full_path, zip_buf.into_inner()).await?;

    let path_str = full_path.to_string_lossy().to_string();
    let res = sqlx::query(
        "INSERT INTO device_backups (device_id, device_name, driver_type, file_path, employee_count, fingerprint_count, triggered_by)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(dev.id)
    .bind(&dev.name)
    .bind(&dev.driver_type)
    .bind(&path_str)
    .bind(emp_count as i64)
    .bind(fp_count as i64)
    .bind(triggered_by)
    .execute(pool)
    .await?;

    let keep_count: i64 = load_settings_map(pool)
        .await
        .ok()
        .and_then(|m| m.get("auto_backup_keep_count").cloned())
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(10)
        .max(1);

    let old_rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, file_path FROM device_backups WHERE device_id = ? ORDER BY id DESC LIMIT -1 OFFSET ?",
    )
    .bind(dev.id)
    .bind(keep_count)
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    for (old_id, old_path) in old_rows {
        let _ = tokio::fs::remove_file(&old_path).await;
        let _ = sqlx::query("DELETE FROM device_backups WHERE id = ?")
            .bind(old_id)
            .execute(pool)
            .await;
    }

    let row = sqlx::query_as::<_, DeviceBackupDto>(
        "SELECT id, device_id, device_name, driver_type, file_path, employee_count, fingerprint_count, triggered_by, created_at
         FROM device_backups WHERE id = ?",
    )
    .bind(res.last_insert_rowid())
    .fetch_one(pool)
    .await?;

    Ok(row)
}

pub async fn backup_all_active_devices(
    pool: &SqlitePool,
    manager: &DeviceConnectionManager,
    triggered_by: &str,
) -> Vec<(String, Result<DeviceBackupDto, String>)> {
    let sql = format!(
        "SELECT {} FROM devices WHERE is_active = 1 AND connection_mode != 'adms' ORDER BY id ASC",
        DEVICE_SELECT_COLS
    );
    let devices = sqlx::query_as::<_, DeviceDto>(&sql)
        .fetch_all(pool)
        .await
        .unwrap_or_default();

    let mut out = Vec::new();
    for dev in &devices {
        let r = backup_device_snapshot(pool, manager, dev, triggered_by)
            .await
            .map_err(|e| e.to_string());
        out.push((dev.name.clone(), r));
    }
    out
}

async fn list_backups(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(q): Query<PageQuery>,
) -> Result<Json<PaginatedResponse<DeviceBackupDto>>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let page_size = get_history_page_limit(&pool).await;
    let page = q.page.unwrap_or(1).max(1);
    let offset = (page - 1) * page_size;

    let total: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM device_backups")
        .fetch_one(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    let items = sqlx::query_as::<_, DeviceBackupDto>(
        "SELECT id, device_id, device_name, driver_type, file_path, employee_count, fingerprint_count, triggered_by, created_at
         FROM device_backups ORDER BY id DESC LIMIT ? OFFSET ?",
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

async fn backup_single_device(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let dev = get_device_by_id(&pool, id).await?;
    match backup_device_snapshot(&pool, &state.device_manager, &dev, "manual").await {
        Ok(b) => {
            record_audit(
                &pool,
                &auth.username,
                "Backup máy chấm công",
                &dev.name,
                &format!("{} NV, {} vân tay (user.dat + 1_attlog.dat)", b.employee_count, b.fingerprint_count),
            )
            .await;
            Ok(Json(serde_json::json!({
                "message": format!("Đã backup {} nhân viên, {} vân tay (gồm user.dat & 1_attlog.dat) từ máy {}", b.employee_count, b.fingerprint_count, dev.name),
                "backup": b
            })))
        }
        Err(e) => Err((StatusCode::BAD_GATEWAY, Json(serde_json::json!({ "error": e.to_string() })))),
    }
}

async fn backup_all_or_selected_devices(
    State(state): State<AppState>,
    auth: AuthUser,
    body: Option<Json<BackupSelectedRequest>>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let sql = format!(
        "SELECT {} FROM devices WHERE connection_mode != 'adms' ORDER BY id ASC",
        DEVICE_SELECT_COLS
    );
    let all_devs = sqlx::query_as::<_, DeviceDto>(&sql)
        .fetch_all(&pool)
        .await
        .unwrap_or_default();

    let filter_ids = body.and_then(|b| b.0.device_ids);
    let targets: Vec<DeviceDto> = match filter_ids {
        Some(ids) if !ids.is_empty() => all_devs.into_iter().filter(|d| ids.contains(&d.id)).collect(),
        _ => all_devs.into_iter().filter(|d| d.is_active == 1).collect(),
    };

    if targets.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Không có máy chấm công nào được chọn" })),
        ));
    }

    let mut ok_count = 0usize;
    for dev in &targets {
        if backup_device_snapshot(&pool, &state.device_manager, dev, "manual")
            .await
            .is_ok()
        {
            ok_count += 1;
        }
    }

    record_audit(
        &pool,
        &auth.username,
        "Backup thủ công máy MCC",
        "devices",
        &format!("{}/{} máy thành công", ok_count, targets.len()),
    )
    .await;

    Ok(Json(serde_json::json!({
        "message": format!("Đã backup thành công {}/{} máy chấm công (đủ file User + Data)", ok_count, targets.len())
    })))
}

async fn restore_backup(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<i64>,
    Json(req): Json<RestoreBackupRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let backup = sqlx::query_as::<_, DeviceBackupDto>(
        "SELECT id, device_id, device_name, driver_type, file_path, employee_count, fingerprint_count, triggered_by, created_at
         FROM device_backups WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?
    .ok_or_else(|| (StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "Không tìm thấy bản backup" }))))?;

    let target_dev = get_device_by_id(&pool, req.target_device_id).await?;
    let zip_bytes = tokio::fs::read(&backup.file_path)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": format!("Không đọc được file backup: {}", e) }))))?;

    let mut archive = ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": format!("File backup ZIP không hợp lệ: {}", e) }))))?;

    let mut user_dat = Vec::new();
    if let Ok(mut f) = archive.by_name("user.dat") {
        let _ = f.read_to_end(&mut user_dat);
    }
    let mut template_fp = Vec::new();
    if let Ok(mut f) = archive.by_name("template.fp10.1") {
        let _ = f.read_to_end(&mut template_fp);
    }

    let employees = decode_zk_usb_user_and_fp(&user_dat, &template_fp);
    let timeout_mins = get_idle_timeout_minutes(&pool).await;
    let cfg = DeviceConfig::from(&target_dev);
    let pushed = state
        .device_manager
        .push_employees(&cfg, &employees, timeout_mins)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, Json(serde_json::json!({ "error": e.to_string() }))))?;

    record_audit(
        &pool,
        &admin.0.username,
        "Khôi phục backup lên máy",
        &target_dev.name,
        &format!("Bản #{} -> Đẩy {} nhân viên", id, pushed),
    )
    .await;

    Ok(Json(serde_json::json!({
        "message": format!("Đã khôi phục {} nhân viên (từ user.dat & template.fp10.1) lên máy {}", pushed, target_dev.name),
        "pushed": pushed
    })))
}

async fn download_backup_file(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<i64>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let backup = sqlx::query_as::<_, DeviceBackupDto>(
        "SELECT id, device_id, device_name, driver_type, file_path, employee_count, fingerprint_count, triggered_by, created_at
         FROM device_backups WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?
    .ok_or_else(|| (StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "Không tìm thấy bản backup" }))))?;

    let bytes = tokio::fs::read(&backup.file_path)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
    let fname = std::path::Path::new(&backup.file_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("device_backup.zip")
        .to_string();

    record_audit(&pool, &admin.0.username, "Tải file backup MCC", &backup.device_name, &fname).await;

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}\"", fname)),
        ],
        bytes,
    ))
}

async fn delete_backup(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    if let Ok(Some((path,))) =
        sqlx::query_as::<_, (String,)>("SELECT file_path FROM device_backups WHERE id = ?")
            .bind(id)
            .fetch_optional(&pool)
            .await
    {
        let _ = tokio::fs::remove_file(&path).await;
    }
    sqlx::query("DELETE FROM device_backups WHERE id = ?")
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    record_audit(&pool, &admin.0.username, "Xóa bản backup máy", &format!("#{}", id), "").await;
    Ok(Json(serde_json::json!({ "message": "Đã xóa bản backup" })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_db;

    #[tokio::test]
    async fn test_backup_zip_contains_usb_user_and_data_files() {
        let pool = init_db(":memory:").await.unwrap();
        let manager = DeviceConnectionManager::new();
        sqlx::query(
            "INSERT INTO devices (name, host, port, comm_key, driver_type, is_active)
             VALUES ('Máy Mock USB', '127.0.0.1', 4370, 0, 'mock', 1)",
        )
        .execute(&pool)
        .await
        .unwrap();

        let dev = get_device_by_id(&pool, 1).await.unwrap();
        let b = backup_device_snapshot(&pool, &manager, &dev, "manual")
            .await
            .unwrap();
        assert!(b.file_path.ends_with(".zip"));

        let bytes = std::fs::read(&b.file_path).unwrap();
        let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();

        let mut user_dat = Vec::new();
        archive.by_name("user.dat").unwrap().read_to_end(&mut user_dat).unwrap();
        assert_eq!(user_dat.len(), 3 * 72);

        let mut fp_dat = Vec::new();
        archive.by_name("template.fp10.1").unwrap().read_to_end(&mut fp_dat).unwrap();
        assert!(!fp_dat.is_empty());

        let mut att_dat = String::new();
        archive.by_name("1_attlog.dat").unwrap().read_to_string(&mut att_dat).unwrap();
        assert!(att_dat.contains("101\t"));

        let decoded = decode_zk_usb_user_and_fp(&user_dat, &fp_dat);
        assert_eq!(decoded.len(), 3);
        assert_eq!(decoded[0].emp_code, "101");
        assert_eq!(decoded[0].password, "123456");
        assert_eq!(decoded[0].fingerprints.len(), 2);

        let _ = std::fs::remove_file(&b.file_path);
    }
}
