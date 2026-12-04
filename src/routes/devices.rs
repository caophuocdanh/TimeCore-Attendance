use crate::auth::{AdminUser, AuthUser};
use crate::device_driver::manager::DeviceConnectionManager;
use crate::device_driver::{DeviceConfig, DeviceEmployee, DeviceFingerprint, DriverType, PushSyncOptions};
use crate::routes::audit::{get_history_page_limit, record_audit, PageQuery, PaginatedResponse};
use crate::routes::employees::to_vietnamese_ascii;
use crate::routes::settings::get_idle_timeout_minutes;
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post, put},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};

#[derive(Serialize, FromRow, Clone)]
pub struct DeviceDto {
    pub id: i64,
    pub name: String,
    pub host: String,
    pub port: i64,
    pub comm_key: i64,
    pub driver_type: String,
    pub is_active: i64,
    pub last_sync_at: Option<String>,
    pub created_at: String,
    pub serial_number: String,
    pub connection_mode: String,
    pub last_heartbeat_at: Option<String>,
    pub adms_push_version: String,
}

impl From<&DeviceDto> for DeviceConfig {
    fn from(d: &DeviceDto) -> Self {
        Self {
            id: d.id,
            name: d.name.clone(),
            host: d.host.clone(),
            port: d.port as u16,
            comm_key: d.comm_key as i32,
            driver_type: DriverType::from_str_lossy(&d.driver_type),
        }
    }
}

#[derive(Deserialize)]
pub struct DeviceUpsertRequest {
    pub name: String,
    pub host: String,
    pub port: Option<i64>,
    pub comm_key: Option<i64>,
    pub driver_type: Option<String>,
    pub is_active: Option<i64>,
    pub serial_number: Option<String>,
    pub connection_mode: Option<String>,
}

#[derive(Deserialize)]
pub struct MultiDeviceRequest {
    pub device_ids: Option<Vec<i64>>,
}

#[derive(Deserialize)]
pub struct PushEmployeesRequest {
    pub emp_codes: Vec<String>,
    pub device_ids: Vec<i64>,
    pub options: Option<PushSyncOptions>,
}

#[derive(Deserialize)]
pub struct DeleteUserOnDevicesRequest {
    pub emp_code: Option<String>,
    pub emp_codes: Option<Vec<String>>,
    pub device_ids: Vec<i64>,
}

#[derive(Serialize, FromRow)]
pub struct SyncHistoryDto {
    pub id: i64,
    pub device_id: Option<i64>,
    pub device_name: String,
    pub sync_type: String,
    pub triggered_by: String,
    pub status: String,
    pub records_fetched: i64,
    pub records_inserted: i64,
    pub message: String,
    pub created_at: String,
}

#[derive(Serialize)]
pub struct SyncLogsResult {
    pub device_id: i64,
    pub device_name: String,
    pub status: String,
    pub records_fetched: usize,
    pub records_inserted: usize,
    pub message: String,
}

#[derive(Serialize)]
pub struct DeviceWithStatusDto {
    #[serde(flatten)]
    pub device: DeviceDto,
    pub online_status: String, // "online" | "offline" | "unknown"
    pub is_tcp_connected: bool,
    pub last_checked_at: Option<String>,
    pub status_message: String,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/devices", get(list_devices).post(create_device))
        .route("/api/devices/check-online", post(check_all_online))
        .route("/api/devices/scan", post(scan_devices_lan))
        .route("/api/devices/:id", put(update_device).delete(delete_device))
        .route("/api/devices/:id/test", post(test_device))
        .route("/api/devices/:id/info", get(get_device_info))
        .route("/api/devices/:id/sync-time", post(sync_device_time))
        .route("/api/devices/:id/fetch-employees", post(fetch_device_employees))
        .route("/api/devices/fetch-all-employees", post(fetch_all_employees))
        .route("/api/devices/push-employees", post(push_employees_to_devices))
        .route("/api/devices/delete-user", post(delete_user_on_devices))
        .route("/api/devices/:id/fetch-logs", post(fetch_device_logs))
        .route("/api/devices/fetch-all-logs", post(fetch_all_logs))
        .route("/api/sync-histories", get(list_sync_histories))
}

pub const DEVICE_SELECT_COLS: &str = "id, name, host, port, comm_key, driver_type, is_active, last_sync_at, created_at, serial_number, connection_mode, last_heartbeat_at, adms_push_version";

fn normalize_connection_mode(mode: Option<&str>) -> &'static str {
    match mode.unwrap_or("pull").trim().to_lowercase().as_str() {
        "adms" => "adms",
        "both" => "both",
        _ => "pull",
    }
}

fn is_recent_heartbeat(last_heartbeat_at: Option<&str>) -> bool {
    let Some(ts) = last_heartbeat_at.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let Ok(dt) = chrono::NaiveDateTime::parse_from_str(ts, "%Y-%m-%d %H:%M:%S") else {
        return false;
    };
    let diff = chrono::Local::now().naive_local() - dt;
    diff.num_seconds() <= 180
}

pub async fn get_device_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<DeviceDto, (StatusCode, Json<serde_json::Value>)> {
    let sql = format!("SELECT {} FROM devices WHERE id = ?", DEVICE_SELECT_COLS);
    sqlx::query_as::<_, DeviceDto>(&sql)
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "Không tìm thấy máy chấm công" }))))
}

pub async fn list_devices_with_status(
    pool: &SqlitePool,
    manager: &DeviceConnectionManager,
) -> Result<Vec<DeviceWithStatusDto>, sqlx::Error> {
    let sql = format!(
        "SELECT {} FROM devices WHERE driver_type != 'mock' ORDER BY id ASC",
        DEVICE_SELECT_COLS
    );
    let rows = sqlx::query_as::<_, DeviceDto>(&sql)
        .fetch_all(pool)
        .await?;

    let statuses = manager.get_all_statuses().await;
    Ok(rows
        .into_iter()
        .map(|d| {
            let st = statuses.get(&d.id).cloned().unwrap_or_default();
            let adms_on = (d.connection_mode == "adms" || d.connection_mode == "both")
                && is_recent_heartbeat(d.last_heartbeat_at.as_deref());
            let (online_status, last_checked_at, status_message) = if d.connection_mode == "adms" {
                if adms_on {
                    (
                        "online".to_string(),
                        d.last_heartbeat_at.clone(),
                        "ADMS Online (Heartbeat)".to_string(),
                    )
                } else {
                    (
                        "offline".to_string(),
                        d.last_heartbeat_at.clone(),
                        "ADMS chờ kết nối từ máy".to_string(),
                    )
                }
            } else {
                let online = match st.online {
                    Some(true) => "online".to_string(),
                    Some(false) => if adms_on { "online".to_string() } else { "offline".to_string() },
                    None => if adms_on { "online".to_string() } else { "unknown".to_string() },
                };
                (online, st.last_checked_at, st.last_message)
            };
            DeviceWithStatusDto {
                device: d,
                online_status,
                is_tcp_connected: st.is_tcp_connected,
                last_checked_at,
                status_message,
            }
        })
        .collect())
}

async fn list_devices(
    State(state): State<AppState>,
    _auth: AuthUser,
) -> Result<Json<Vec<DeviceWithStatusDto>>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let rows = list_devices_with_status(&pool, &state.device_manager)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
    Ok(Json(rows))
}

pub async fn connect_all_active_devices(pool: &SqlitePool, manager: &DeviceConnectionManager) {
    let sql = format!(
        "SELECT {} FROM devices WHERE is_active = 1 AND driver_type != 'mock' AND connection_mode != 'adms' ORDER BY id ASC",
        DEVICE_SELECT_COLS
    );
    let devices = sqlx::query_as::<_, DeviceDto>(&sql)
        .fetch_all(pool)
        .await
        .unwrap_or_default();

    let timeout_mins = get_idle_timeout_minutes(pool).await;
    let mut handles = Vec::with_capacity(devices.len());
    for dev in devices {
        let mgr = manager.clone();
        let cfg = DeviceConfig::from(&dev);
        handles.push(tokio::spawn(async move {
            let _ = mgr.test_connection(&cfg, timeout_mins).await;
        }));
    }
    for h in handles {
        let _ = h.await;
    }
}

async fn check_all_online(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<DeviceWithStatusDto>>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    connect_all_active_devices(&pool, &state.device_manager).await;

    let rows = list_devices_with_status(&pool, &state.device_manager)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
    let on_cnt = rows.iter().filter(|r| r.online_status == "online").count();
    record_audit(
        &pool,
        &auth.username,
        "Kiểm tra Online tất cả MCC",
        &format!("{} máy", rows.len()),
        &format!("Online: {}/{}", on_cnt, rows.len()),
    )
    .await;
    Ok(Json(rows))
}

#[derive(Deserialize, Default)]
pub struct ScanDevicesRequest {
    pub subnet: Option<String>,
    pub port: Option<u16>,
    pub ports: Option<String>,
    pub verify_zkteco: Option<bool>,
    pub timeout_ms: Option<u64>,
}

#[derive(Serialize)]
pub struct ScannedDeviceDto {
    pub host: String,
    pub port: u16,
    pub device_name: Option<String>,
    pub serial_number: Option<String>,
    pub already_added: bool,
}

fn parse_ports_spec(spec: Option<&str>, fallback: Option<u16>) -> Result<Vec<u16>, String> {
    let raw = spec.unwrap_or("").trim();
    if raw.is_empty() {
        let p = fallback.unwrap_or(4370);
        if p == 0 {
            return Err("Cổng phải nằm trong khoảng 1..65535".to_string());
        }
        return Ok(vec![p]);
    }

    let mut result = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for part in raw.split(|c| c == ',' || c == ';') {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        if let Some((a, b)) = token.split_once('-') {
            let start: u16 = a
                .trim()
                .parse()
                .map_err(|_| format!("Cổng bắt đầu không hợp lệ: {}", a.trim()))?;
            let end: u16 = b
                .trim()
                .parse()
                .map_err(|_| format!("Cổng kết thúc không hợp lệ: {}", b.trim()))?;
            if start == 0 || start > end {
                return Err(format!("Dải cổng không hợp lệ: {}", token));
            }
            for p in start..=end {
                if seen.insert(p) {
                    result.push(p);
                }
            }
        } else {
            let p: u16 = token
                .parse()
                .map_err(|_| format!("Cổng không hợp lệ: {}", token))?;
            if p == 0 {
                return Err("Cổng phải lớn hơn 0".to_string());
            }
            if seen.insert(p) {
                result.push(p);
            }
        }
    }

    if result.is_empty() {
        return Err("Danh sách cổng không được để trống".to_string());
    }
    Ok(result)
}

fn detect_local_subnet() -> String {
    if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(std::net::SocketAddr::V4(v4)) = sock.local_addr() {
                let oct = v4.ip().octets();
                return format!("{}.{}.{}", oct[0], oct[1], oct[2]);
            }
        }
    }
    "192.168.1".to_string()
}

async fn scan_devices_lan(
    State(state): State<AppState>,
    admin: AdminUser,
    body: Option<Json<ScanDevicesRequest>>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    use crate::device_driver::zkteco::ZktecoDriver;
    use crate::device_driver::AttendanceDeviceDriver;
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::sync::Semaphore;

    let req = body.map(|b| b.0).unwrap_or_default();
    let raw_target = req.subnet.unwrap_or_default().trim().to_string();

    let (is_single_ip, subnet_label, hosts): (bool, String, Vec<String>) = if raw_target.is_empty() {
        let sub = detect_local_subnet();
        let list = (1..=254u8).map(|i| format!("{}.{}", sub, i)).collect();
        (false, sub, list)
    } else if let Ok(ip) = raw_target.parse::<std::net::Ipv4Addr>() {
        let ip_str = ip.to_string();
        (true, ip_str.clone(), vec![ip_str])
    } else {
        let parts: Vec<&str> = raw_target.trim_end_matches('.').split('.').collect();
        if parts.len() == 3 && parts.iter().all(|p| p.parse::<u8>().is_ok()) {
            let sub = format!("{}.{}.{}", parts[0], parts[1], parts[2]);
            let list = (1..=254u8).map(|i| format!("{}.{}", sub, i)).collect();
            (false, sub, list)
        } else {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": "IP / Dải IP không hợp lệ (VD: 192.168.1 hoặc 192.168.1.201)"
                })),
            ));
        }
    };

    let ports = parse_ports_spec(req.ports.as_deref(), req.port).map_err(|msg| {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": msg })),
        )
    })?;

    if !is_single_ip && ports.len() > 32 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "Quét cả dải LAN (/24) hỗ trợ tối đa 32 cổng mỗi lượt. Để quét dải cổng rộng hơn, hãy nhập IP cụ thể của máy (VD: 192.168.1.201)."
            })),
        ));
    }

    let verify_zkteco = req.verify_zkteco.unwrap_or(ports.len() > 1);
    let default_timeout = if is_single_ip { 200 } else { 300 };
    let timeout_ms = req.timeout_ms.unwrap_or(default_timeout).clamp(100, 2000);
    let concurrency = if is_single_ip { 256 } else { 128 };

    let pool = state.get_pool().await;
    let existing: Vec<(String, i64)> = sqlx::query_as("SELECT host, port FROM devices")
        .fetch_all(&pool)
        .await
        .unwrap_or_default();

    let sem = Arc::new(Semaphore::new(concurrency));
    let mut handles = Vec::with_capacity(hosts.len() * ports.len().min(64));
    for host in &hosts {
        for &port in &ports {
            let permit = sem.clone();
            let host = host.clone();
            handles.push(tokio::spawn(async move {
                let _p = permit.acquire().await.ok()?;
                let addr = format!("{}:{}", host, port);
                let conn = tokio::time::timeout(
                    Duration::from_millis(timeout_ms),
                    tokio::net::TcpStream::connect(&addr),
                )
                .await;
                if !matches!(conn, Ok(Ok(_))) {
                    return None;
                }

                let cfg = DeviceConfig {
                    id: 0,
                    name: host.clone(),
                    host: host.clone(),
                    port,
                    comm_key: 0,
                    driver_type: DriverType::Zkteco,
                };
                let mut drv = ZktecoDriver::new(cfg);
                let info_res = tokio::time::timeout(
                    Duration::from_millis(2200),
                    drv.get_device_info(),
                )
                .await;
                let _ = drv.disconnect().await;

                match info_res {
                    Ok(Ok(info)) => Some((host, port, info.device_name, info.serial_number)),
                    _ if !verify_zkteco => Some((host, port, None, None)),
                    _ => None,
                }
            }));
        }
    }

    let mut found = Vec::new();
    for h in handles {
        if let Ok(Some((host, port, device_name, serial_number))) = h.await {
            let already_added = existing
                .iter()
                .any(|(eh, ep)| eh.trim() == host && *ep == port as i64);
            found.push(ScannedDeviceDto {
                host,
                port,
                device_name,
                serial_number,
                already_added,
            });
        }
    }

    let ports_label = req
        .ports
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| ports[0].to_string());
    let target_label = if is_single_ip {
        format!("{}:{}", subnet_label, ports_label)
    } else {
        format!("{}.0/24:{}", subnet_label, ports_label)
    };

    record_audit(
        &pool,
        &admin.0.username,
        "Quét MCC trong mạng LAN",
        &target_label,
        &format!("Tìm thấy {} thiết bị", found.len()),
    )
    .await;

    Ok(Json(serde_json::json!({
        "mode": if is_single_ip { "single_ip" } else { "subnet" },
        "subnet": subnet_label,
        "target": target_label,
        "port": ports[0],
        "ports_count": ports.len(),
        "devices": found
    })))
}

async fn create_device(
    State(state): State<AppState>,
    admin: AdminUser,
    Json(req): Json<DeviceUpsertRequest>,
) -> Result<Json<DeviceDto>, (StatusCode, Json<serde_json::Value>)> {
    if req.name.trim().is_empty() || req.host.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Tên máy và IP/Domain không được trống" })),
        ));
    }
    let driver = DriverType::from_str_lossy(req.driver_type.as_deref().unwrap_or("zkteco"));
    if driver == DriverType::Mock {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Hệ thống không hỗ trợ thêm máy giả lập" })),
        ));
    }
    let pool = state.get_pool().await;
    let sn = req.serial_number.as_deref().unwrap_or("").trim().to_string();
    let conn_mode = normalize_connection_mode(req.connection_mode.as_deref());
    let res = sqlx::query(
        "INSERT INTO devices (name, host, port, comm_key, driver_type, is_active, serial_number, connection_mode) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(req.name.trim())
    .bind(req.host.trim())
    .bind(req.port.unwrap_or(4370))
    .bind(req.comm_key.unwrap_or(0))
    .bind(driver.as_str())
    .bind(if req.is_active.unwrap_or(1) != 0 { 1 } else { 0 })
    .bind(&sn)
    .bind(conn_mode)
    .execute(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    record_audit(&pool, &admin.0.username, "Thêm máy chấm công", req.name.trim(), req.host.trim()).await;
    Ok(Json(get_device_by_id(&pool, res.last_insert_rowid()).await?))
}

async fn update_device(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<i64>,
    Json(req): Json<DeviceUpsertRequest>,
) -> Result<Json<DeviceDto>, (StatusCode, Json<serde_json::Value>)> {
    if req.name.trim().is_empty() || req.host.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Tên máy và IP/Domain không được trống" })),
        ));
    }
    let driver = DriverType::from_str_lossy(req.driver_type.as_deref().unwrap_or("zkteco"));
    if driver == DriverType::Mock {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Hệ thống không hỗ trợ sử dụng máy giả lập" })),
        ));
    }
    let pool = state.get_pool().await;
    let sn = req.serial_number.as_deref().unwrap_or("").trim().to_string();
    let conn_mode = normalize_connection_mode(req.connection_mode.as_deref());
    sqlx::query(
        "UPDATE devices SET name = ?, host = ?, port = ?, comm_key = ?, driver_type = ?, is_active = ?, serial_number = ?, connection_mode = ? WHERE id = ?",
    )
    .bind(req.name.trim())
    .bind(req.host.trim())
    .bind(req.port.unwrap_or(4370))
    .bind(req.comm_key.unwrap_or(0))
    .bind(driver.as_str())
    .bind(if req.is_active.unwrap_or(1) != 0 { 1 } else { 0 })
    .bind(&sn)
    .bind(conn_mode)
    .bind(id)
    .execute(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    record_audit(&pool, &admin.0.username, "Sửa máy chấm công", req.name.trim(), req.host.trim()).await;
    Ok(Json(get_device_by_id(&pool, id).await?))
}

async fn delete_device(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    sqlx::query("DELETE FROM devices WHERE id = ?")
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
    record_audit(&pool, &admin.0.username, "Xóa máy chấm công", &format!("ID {}", id), "").await;
    Ok(Json(serde_json::json!({ "message": "Đã xóa máy chấm công" })))
}

async fn test_device(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let dev = get_device_by_id(&pool, id).await?;
    let timeout_mins = get_idle_timeout_minutes(&pool).await;
    let cfg = DeviceConfig::from(&dev);

    match state.device_manager.test_connection(&cfg, timeout_mins).await {
        Ok(info) => {
            record_audit(&pool, &auth.username, "Kiểm tra kết nối MCC", &dev.name, &info.message).await;
            Ok(Json(serde_json::json!(info)))
        }
        Err(e) => {
            let msg = e.to_string();
            record_audit(&pool, &auth.username, "Kiểm tra kết nối MCC lỗi", &dev.name, &msg).await;
            Err((
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "error": msg })),
            ))
        }
    }
}

async fn get_device_info(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let dev = get_device_by_id(&pool, id).await?;
    let timeout_mins = get_idle_timeout_minutes(&pool).await;
    let cfg = DeviceConfig::from(&dev);

    match state.device_manager.get_device_info(&cfg, timeout_mins).await {
        Ok(info) => {
            record_audit(
                &pool,
                &auth.username,
                "Xem thông tin MCC",
                &dev.name,
                info.serial_number.as_deref().unwrap_or(""),
            )
            .await;
            Ok(Json(serde_json::json!(info)))
        }
        Err(e) => {
            let msg = e.to_string();
            record_audit(&pool, &auth.username, "Xem thông tin MCC lỗi", &dev.name, &msg).await;
            Err((
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "error": msg })),
            ))
        }
    }
}

#[derive(Deserialize, Default)]
pub struct SyncTimeRequest {
    pub target_time: Option<String>,
    pub offset_minutes: Option<i64>,
}

async fn sync_device_time(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<i64>,
    body: Option<Json<SyncTimeRequest>>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let dev = get_device_by_id(&pool, id).await?;
    let timeout_mins = get_idle_timeout_minutes(&pool).await;
    let cfg = DeviceConfig::from(&dev);

    let custom_time = if let Some(Json(req)) = body {
        if let Some(t_str) = req.target_time.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let parsed = chrono::NaiveDateTime::parse_from_str(t_str, "%Y-%m-%d %H:%M:%S")
                .or_else(|_| chrono::NaiveDateTime::parse_from_str(t_str, "%Y-%m-%dT%H:%M:%S"))
                .or_else(|_| chrono::NaiveDateTime::parse_from_str(t_str, "%Y-%m-%dT%H:%M"))
                .map_err(|_| {
                    (
                        StatusCode::BAD_REQUEST,
                        Json(serde_json::json!({ "error": "Định dạng thời gian không hợp lệ (YYYY-MM-DD HH:MM:SS)" })),
                    )
                })?;
            Some(parsed)
        } else if let Some(offset) = req.offset_minutes {
            Some(chrono::Local::now().naive_local() + chrono::Duration::minutes(offset))
        } else {
            None
        }
    } else {
        None
    };

    match state
        .device_manager
        .sync_time_at(&cfg, custom_time, timeout_mins)
        .await
    {
        Ok(t) => {
            record_audit(&pool, &auth.username, "Đồng bộ giờ máy", &dev.name, &t).await;
            Ok(Json(serde_json::json!({ "message": format!("Đã đồng bộ giờ máy chấm công: {}", t) })))
        }
        Err(e) => {
            let msg = e.to_string();
            record_audit(&pool, &auth.username, "Đồng bộ giờ máy lỗi", &dev.name, &msg).await;
            Err((
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "error": msg })),
            ))
        }
    }
}

pub async fn sync_employees_for_device(
    pool: &SqlitePool,
    manager: &DeviceConnectionManager,
    dev: &DeviceDto,
) -> Result<(usize, usize, String), String> {
    let timeout_mins = get_idle_timeout_minutes(pool).await;
    let cfg = DeviceConfig::from(dev);

    match manager.fetch_employees(&cfg, timeout_mins).await {
        Ok(list) => {
            let fetched = list.len();
            let mut inserted = 0usize;
            let (def_dept_id, def_dept_name) =
                crate::routes::departments::get_default_department(pool)
                    .await
                    .map(|(id, name)| (Some(id), name))
                    .unwrap_or((None, String::new()));

            for emp in &list {
                let ascii_name = to_vietnamese_ascii(&emp.full_name);
                let res = sqlx::query(
                    "INSERT INTO employees (emp_code, full_name, full_name_ascii, department, department_id, status, device_privilege, card_number, device_password, photo_base64)
                     VALUES (?, ?, ?, ?, ?, 'active', ?, ?, ?, ?)
                     ON CONFLICT(emp_code) DO UPDATE SET
                        full_name = CASE WHEN employees.is_deleted = 1 AND excluded.full_name != '' THEN excluded.full_name ELSE employees.full_name END,
                        full_name_ascii = CASE WHEN employees.is_deleted = 1 OR employees.full_name_ascii = '' THEN excluded.full_name_ascii ELSE employees.full_name_ascii END,
                        department_id = COALESCE(employees.department_id, excluded.department_id),
                        department = CASE WHEN employees.department = '' THEN excluded.department ELSE employees.department END,
                        status = 'active',
                        is_deleted = 0,
                        deleted_at = NULL,
                        device_privilege = excluded.device_privilege,
                        card_number = CASE WHEN excluded.card_number != '' THEN excluded.card_number ELSE employees.card_number END,
                        device_password = CASE WHEN excluded.device_password != '' THEN excluded.device_password ELSE employees.device_password END,
                        photo_base64 = CASE WHEN excluded.photo_base64 != '' THEN excluded.photo_base64 ELSE employees.photo_base64 END,
                        updated_at = datetime('now', 'localtime')",
                )
                .bind(&emp.emp_code)
                .bind(&emp.full_name)
                .bind(&ascii_name)
                .bind(&def_dept_name)
                .bind(def_dept_id)
                .bind(emp.privilege as i64)
                .bind(&emp.card_number)
                .bind(&emp.password)
                .bind(&emp.photo_base64)
                .execute(pool)
                .await
                .map_err(|e| e.to_string())?;

                if res.rows_affected() > 0 {
                    // Nếu trước đó chưa có trong DB (insert mới) -> đếm; (SQLite upsert trả rows_affected=1 cho cả update, nên kiểm tra nhanh không quá quan trọng)
                    inserted += 1;
                }

                for fp in &emp.fingerprints {
                    let _ = sqlx::query(
                        "INSERT INTO employee_fingerprints (emp_code, finger_index, template_data, valid, updated_at)
                         VALUES (?, ?, ?, ?, datetime('now', 'localtime'))
                         ON CONFLICT(emp_code, finger_index) DO UPDATE SET
                            template_data = excluded.template_data,
                            valid = excluded.valid,
                            updated_at = datetime('now', 'localtime')",
                    )
                    .bind(&emp.emp_code)
                    .bind(fp.finger_index as i64)
                    .bind(&fp.template_data)
                    .bind(fp.valid as i64)
                    .execute(pool)
                    .await;
                }
            }

            let fp_total: usize = list.iter().map(|e| e.fingerprints.len()).sum();
            let msg = format!(
                "Tải {} nhân viên & {} vân tay từ máy {}",
                fetched, fp_total, dev.name
            );
            let _ = sqlx::query(
                "INSERT INTO sync_histories (device_id, sync_type, triggered_by, status, records_fetched, records_inserted, message)
                 VALUES (?, 'employees', 'manual', 'success', ?, ?, ?)",
            )
            .bind(dev.id)
            .bind(fetched as i64)
            .bind(inserted as i64)
            .bind(&msg)
            .execute(pool)
            .await;

            Ok((fetched, inserted, msg))
        }
        Err(e) => {
            let err_msg = e.to_string();
            let _ = sqlx::query(
                "INSERT INTO sync_histories (device_id, sync_type, triggered_by, status, records_fetched, records_inserted, message)
                 VALUES (?, 'employees', 'manual', 'error', 0, 0, ?)",
            )
            .bind(dev.id)
            .bind(&err_msg)
            .execute(pool)
            .await;
            Err(err_msg)
        }
    }
}

async fn fetch_device_employees(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let dev = get_device_by_id(&pool, id).await?;
    match sync_employees_for_device(&pool, &state.device_manager, &dev).await {
        Ok((fetched, inserted, msg)) => {
            record_audit(&pool, &auth.username, "Tải nhân viên từ MCC", &dev.name, &msg).await;
            Ok(Json(serde_json::json!({
                "records_fetched": fetched,
                "records_inserted": inserted,
                "message": msg
            })))
        }
        Err(err) => {
            record_audit(&pool, &auth.username, "Tải nhân viên từ MCC lỗi", &dev.name, &err).await;
            Err((StatusCode::BAD_GATEWAY, Json(serde_json::json!({ "error": err }))))
        }
    }
}

async fn fetch_all_employees(
    State(state): State<AppState>,
    auth: AuthUser,
    body: Option<Json<MultiDeviceRequest>>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let sql = format!(
        "SELECT {} FROM devices WHERE is_active = 1 AND connection_mode != 'adms' ORDER BY id ASC",
        DEVICE_SELECT_COLS
    );
    let all_devs = sqlx::query_as::<_, DeviceDto>(&sql)
        .fetch_all(&pool)
        .await
        .unwrap_or_default();

    let filter_ids = body.and_then(|b| b.0.device_ids);
    let targets: Vec<DeviceDto> = match filter_ids {
        Some(ids) if !ids.is_empty() => all_devs.into_iter().filter(|d| ids.contains(&d.id)).collect(),
        _ => all_devs,
    };

    let mut total_fetched = 0usize;
    let mut ok_devices = 0usize;
    let mut details = Vec::new();
    for dev in &targets {
        match sync_employees_for_device(&pool, &state.device_manager, dev).await {
            Ok((f, _, msg)) => {
                total_fetched += f;
                ok_devices += 1;
                details.push(serde_json::json!({ "device": dev.name, "status": "success", "message": msg }));
            }
            Err(err) => {
                details.push(serde_json::json!({ "device": dev.name, "status": "error", "message": err }));
            }
        }
    }

    let summary_msg = format!(
        "Đã tải nhân viên từ {}/{} máy (tổng {} lượt NV)",
        ok_devices,
        targets.len(),
        total_fetched
    );
    record_audit(
        &pool,
        &auth.username,
        "Tải nhân viên nhiều MCC",
        &format!("{} máy", targets.len()),
        &summary_msg,
    )
    .await;

    Ok(Json(serde_json::json!({
        "message": summary_msg,
        "details": details
    })))
}

async fn push_employees_to_devices(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<PushEmployeesRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    if req.emp_codes.is_empty() || req.device_ids.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Vui lòng chọn ít nhất 1 nhân viên và 1 máy chấm công" })),
        ));
    }
    let pool = state.get_pool().await;
    let mut employees_to_push = Vec::new();

    for code in &req.emp_codes {
        let row: Option<(String, String, String, i64, String, String, String)> = sqlx::query_as(
            "SELECT emp_code, full_name, full_name_ascii, device_privilege, card_number, device_password, photo_base64
             FROM employees WHERE emp_code = ?",
        )
        .bind(code.trim())
        .fetch_optional(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

        if let Some((emp_code, full_name, full_name_ascii, priv_i, card, pass, photo)) = row {
            let fps: Vec<(i64, Vec<u8>, i64)> = sqlx::query_as(
                "SELECT finger_index, template_data, valid FROM employee_fingerprints WHERE emp_code = ?",
            )
            .bind(&emp_code)
            .fetch_all(&pool)
            .await
            .unwrap_or_default();

            // Khi đồng bộ lên máy chấm công luôn dùng tên không dấu
            let device_name = if full_name_ascii.trim().is_empty() {
                to_vietnamese_ascii(&full_name)
            } else {
                full_name_ascii
            };

            employees_to_push.push(DeviceEmployee {
                emp_code,
                full_name: device_name,
                privilege: priv_i as u8,
                card_number: card,
                password: pass,
                fingerprints: fps
                    .into_iter()
                    .map(|(fi, data, v)| DeviceFingerprint {
                        finger_index: fi as u8,
                        template_data: data,
                        valid: v as u8,
                    })
                    .collect(),
                photo_base64: photo,
            });
        }
    }

    let timeout_mins = get_idle_timeout_minutes(&pool).await;
    let mut opts = req.options.unwrap_or_default();
    if auth.role != "admin" {
        opts.sync_privilege = false;
        opts.sync_password = false;
    }
    let mut ok_count = 0usize;
    let mut results = Vec::new();
    for dev_id in &req.device_ids {
        if let Ok(dev) = get_device_by_id(&pool, *dev_id).await {
            if dev.connection_mode == "adms" && !dev.serial_number.trim().is_empty() {
                let mut queued = 0usize;
                for emp in &employees_to_push {
                    let cmd = format!(
                        "DATA UPDATE USERINFO PIN={}\tName={}\tPri={}\tPasswd={}\tCard={}",
                        emp.emp_code,
                        emp.full_name,
                        if opts.sync_privilege { emp.privilege } else { 0 },
                        if opts.sync_password { emp.password.as_str() } else { "" },
                        emp.card_number
                    );
                    if crate::routes::adms::queue_adms_command(&pool, dev.id, &dev.serial_number, &cmd)
                        .await
                        .is_ok()
                    {
                        queued += 1;
                    }
                }
                ok_count += 1;
                results.push(format!("{}: đã xếp hàng ADMS {} NV", dev.name, queued));
                continue;
            }
            let cfg = DeviceConfig::from(&dev);
            match state
                .device_manager
                .push_employees_with_options(&cfg, &employees_to_push, &opts, timeout_mins)
                .await
            {
                Ok(n) => {
                    ok_count += 1;
                    results.push(format!("{}: đẩy {} NV", dev.name, n));
                }
                Err(e) => {
                    results.push(format!("{}: lỗi {}", dev.name, e));
                }
            }
        }
    }

    let mut synced_fields = Vec::new();
    if opts.sync_name { synced_fields.push("Tên"); }
    if opts.sync_privilege { synced_fields.push("Quyền"); }
    if opts.sync_card { synced_fields.push("Thẻ"); }
    if opts.sync_password { synced_fields.push("Mật khẩu"); }
    if opts.sync_fingerprints { synced_fields.push("Vân tay"); }

    record_audit(
        &pool,
        &auth.username,
        "Đồng bộ NV lên máy MCC",
        &format!("{} NV -> {} máy [{}]", employees_to_push.len(), req.device_ids.len(), synced_fields.join(", ")),
        &results.join("; "),
    )
    .await;

    Ok(Json(serde_json::json!({
        "message": format!("Hoàn tất đồng bộ lên {}/{} máy: {}", ok_count, req.device_ids.len(), results.join(" | "))
    })))
}

async fn delete_user_on_devices(
    State(state): State<AppState>,
    admin: AdminUser,
    Json(req): Json<DeleteUserOnDevicesRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let mut codes: Vec<String> = req.emp_codes.unwrap_or_default();
    if let Some(single) = req.emp_code {
        let s = single.trim().to_string();
        if !s.is_empty() && !codes.iter().any(|x| x == &s) {
            codes.push(s);
        }
    }
    if codes.is_empty() || req.device_ids.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Vui lòng chọn ít nhất 1 nhân viên và 1 máy chấm công" })),
        ));
    }
    let pool = state.get_pool().await;
    let timeout_mins = get_idle_timeout_minutes(&pool).await;
    let mut msgs = Vec::new();
    for dev_id in &req.device_ids {
        if let Ok(dev) = get_device_by_id(&pool, *dev_id).await {
            if dev.connection_mode == "adms" && !dev.serial_number.trim().is_empty() {
                let mut queued = 0usize;
                for code in &codes {
                    let cmd = format!("DATA DELETE USERINFO PIN={}", code.trim());
                    if crate::routes::adms::queue_adms_command(&pool, dev.id, &dev.serial_number, &cmd)
                        .await
                        .is_ok()
                    {
                        queued += 1;
                    }
                }
                msgs.push(format!("{}: đã xếp hàng ADMS xóa {}/{}", dev.name, queued, codes.len()));
                continue;
            }
            let cfg = DeviceConfig::from(&dev);
            let mut del_ok = 0usize;
            let mut last_err = String::new();
            for code in &codes {
                match state
                    .device_manager
                    .delete_user(&cfg, code.trim(), timeout_mins)
                    .await
                {
                    Ok(_) => del_ok += 1,
                    Err(e) => last_err = e.to_string(),
                }
            }
            if del_ok == codes.len() {
                msgs.push(format!("{}: Đã xóa {} NV", dev.name, del_ok));
            } else {
                msgs.push(format!("{}: Xóa {}/{} NV ({})", dev.name, del_ok, codes.len(), last_err));
            }
        }
    }

    record_audit(
        &pool,
        &admin.0.username,
        "Xóa NV trên máy MCC",
        &codes.join(", "),
        &msgs.join("; "),
    )
    .await;
    Ok(Json(serde_json::json!({ "message": msgs.join(" | ") })))
}

pub async fn sync_logs_for_device(
    pool: &SqlitePool,
    manager: &DeviceConnectionManager,
    dev: &DeviceDto,
    triggered_by: &str,
) -> SyncLogsResult {
    let timeout_mins = get_idle_timeout_minutes(pool).await;
    let cfg = DeviceConfig::from(dev);

    match manager.fetch_logs(&cfg, timeout_mins).await {
        Ok(logs) => {
            let fetched = logs.len();
            let mut inserted = 0usize;
            for log in &logs {
                if let Ok(res) = sqlx::query(
                    "INSERT OR IGNORE INTO attendance_logs (emp_code, device_id, punch_time, verify_mode, is_manual)
                     VALUES (?, ?, ?, ?, 0)",
                )
                .bind(&log.emp_code)
                .bind(dev.id)
                .bind(&log.punch_time)
                .bind(&log.verify_mode)
                .execute(pool)
                .await
                {
                    if res.rows_affected() > 0 {
                        inserted += 1;
                    }
                }
            }

            let _ = sqlx::query(
                "UPDATE devices SET last_sync_at = datetime('now', 'localtime') WHERE id = ?",
            )
            .bind(dev.id)
            .execute(pool)
            .await;

            let msg = format!("Tải {} bản ghi, lưu mới {} bản ghi", fetched, inserted);
            let _ = sqlx::query(
                "INSERT INTO sync_histories (device_id, sync_type, triggered_by, status, records_fetched, records_inserted, message)
                 VALUES (?, 'logs', ?, 'success', ?, ?, ?)",
            )
            .bind(dev.id)
            .bind(triggered_by)
            .bind(fetched as i64)
            .bind(inserted as i64)
            .bind(&msg)
            .execute(pool)
            .await;

            SyncLogsResult {
                device_id: dev.id,
                device_name: dev.name.clone(),
                status: "success".to_string(),
                records_fetched: fetched,
                records_inserted: inserted,
                message: msg,
            }
        }
        Err(e) => {
            let err_msg = e.to_string();
            let _ = sqlx::query(
                "INSERT INTO sync_histories (device_id, sync_type, triggered_by, status, records_fetched, records_inserted, message)
                 VALUES (?, 'logs', ?, 'error', 0, 0, ?)",
            )
            .bind(dev.id)
            .bind(triggered_by)
            .bind(&err_msg)
            .execute(pool)
            .await;

            SyncLogsResult {
                device_id: dev.id,
                device_name: dev.name.clone(),
                status: "error".to_string(),
                records_fetched: 0,
                records_inserted: 0,
                message: err_msg,
            }
        }
    }
}

async fn fetch_device_logs(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<i64>,
) -> Result<Json<SyncLogsResult>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let dev = get_device_by_id(&pool, id).await?;
    let res = sync_logs_for_device(&pool, &state.device_manager, &dev, "manual").await;
    if res.status == "error" {
        record_audit(&pool, &auth.username, "Tải chấm công từ MCC lỗi", &dev.name, &res.message).await;
        return Err((
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({ "error": res.message })),
        ));
    }
    record_audit(&pool, &auth.username, "Tải chấm công từ MCC", &dev.name, &res.message).await;
    Ok(Json(res))
}

pub async fn sync_all_active_devices(
    pool: &SqlitePool,
    manager: &DeviceConnectionManager,
    triggered_by: &str,
) -> Vec<SyncLogsResult> {
    let sql = format!(
        "SELECT {} FROM devices WHERE is_active = 1 AND connection_mode != 'adms' ORDER BY id ASC",
        DEVICE_SELECT_COLS
    );
    let devices = sqlx::query_as::<_, DeviceDto>(&sql)
        .fetch_all(pool)
        .await
        .unwrap_or_default();

    let mut results = Vec::new();
    for dev in &devices {
        let r = sync_logs_for_device(pool, manager, dev, triggered_by).await;
        results.push(r);
    }
    results
}

async fn fetch_all_logs(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SyncLogsResult>>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let results = sync_all_active_devices(&pool, &state.device_manager, "manual").await;
    let total_fetched: usize = results.iter().map(|r| r.records_fetched).sum();
    let total_inserted: usize = results.iter().map(|r| r.records_inserted).sum();
    record_audit(
        &pool,
        &auth.username,
        "Tải chấm công nhiều MCC",
        &format!("{} máy", results.len()),
        &format!("Tải {} lượt (lưu mới {})", total_fetched, total_inserted),
    )
    .await;
    Ok(Json(results))
}

async fn list_sync_histories(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(q): Query<PageQuery>,
) -> Result<Json<PaginatedResponse<SyncHistoryDto>>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let page_size = get_history_page_limit(&pool).await;
    let page = q.page.unwrap_or(1).max(1);
    let offset = (page - 1) * page_size;

    let total: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM sync_histories")
        .fetch_one(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    let items = sqlx::query_as::<_, SyncHistoryDto>(
        "SELECT h.id, h.device_id, COALESCE(d.name, 'Đã xóa') AS device_name,
                h.sync_type, h.triggered_by, h.status, h.records_fetched, h.records_inserted, h.message, h.created_at
         FROM sync_histories h
         LEFT JOIN devices d ON d.id = h.device_id
         ORDER BY h.id DESC
         LIMIT ? OFFSET ?",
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_db;
    use crate::routes::backups::backup_device_snapshot;

    #[tokio::test]
    async fn test_sync_employees_and_logs_dedup() {
        let pool = init_db(":memory:").await.unwrap();
        let manager = DeviceConnectionManager::new();

        sqlx::query(
            "INSERT INTO devices (name, host, port, comm_key, driver_type, is_active)
             VALUES ('Máy Mock', '127.0.0.1', 4370, 0, 'mock', 1)",
        )
        .execute(&pool)
        .await
        .unwrap();

        let dev = get_device_by_id(&pool, 1).await.unwrap();
        let (fetched, _, _) = sync_employees_for_device(&pool, &manager, &dev)
            .await
            .unwrap();
        assert_eq!(fetched, 3);

        // Kiểm tra lưu vân tay & mật khẩu máy từ MockDriver
        let fp_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM employee_fingerprints")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(fp_count.0, 3);

        let priv_101: (i64, String) =
            sqlx::query_as("SELECT device_privilege, device_password FROM employees WHERE emp_code = '101'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(priv_101.0, 14);
        assert_eq!(priv_101.1, "123456");

        // Tải công lần 1 & 2 chống trùng lặp
        let res1 = sync_logs_for_device(&pool, &manager, &dev, "manual").await;
        assert_eq!(res1.records_inserted, 6);
        let res2 = sync_logs_for_device(&pool, &manager, &dev, "scheduler").await;
        assert_eq!(res2.records_inserted, 0);

        // Test Backup máy chấm công chuẩn máy
        let b = backup_device_snapshot(&pool, &manager, &dev, "manual")
            .await
            .unwrap();
        assert_eq!(b.employee_count, 3);
        assert_eq!(b.fingerprint_count, 3);
        assert!(std::path::Path::new(&b.file_path).exists());
        let _ = std::fs::remove_file(&b.file_path);
    }

    #[test]
    fn test_parse_ports_spec() {
        assert_eq!(parse_ports_spec(None, None).unwrap(), vec![4370]);
        assert_eq!(parse_ports_spec(Some(""), Some(5005)).unwrap(), vec![5005]);
        assert_eq!(
            parse_ports_spec(Some("4370, 4371, 4370, 4373-4375"), None).unwrap(),
            vec![4370, 4371, 4373, 4374, 4375]
        );
        assert!(parse_ports_spec(Some("0"), None).is_err());
        assert!(parse_ports_spec(Some("4380-4370"), None).is_err());
        assert!(parse_ports_spec(Some("abc"), None).is_err());
    }
}
