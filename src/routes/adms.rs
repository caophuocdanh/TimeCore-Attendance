use crate::routes::employees::to_vietnamese_ascii;
use crate::state::AppState;
use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Router,
};
use serde::Deserialize;
use sqlx::SqlitePool;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/iclock/cdata", get(adms_cdata_get).post(adms_cdata_post))
        .route("/iclock/getrequest", get(adms_getrequest))
        .route("/iclock/devicecmd", post(adms_devicecmd))
}

#[derive(Deserialize, Default)]
struct AdmsQuery {
    #[serde(rename = "SN")]
    sn: Option<String>,
    table: Option<String>,
    pushver: Option<String>,
}

struct AdmsDeviceRow {
    id: i64,
    serial_number: String,
}

async fn resolve_adms_device(
    pool: &SqlitePool,
    sn: &str,
    pushver: Option<&str>,
) -> Option<AdmsDeviceRow> {
    let sn = sn.trim();
    if sn.is_empty() {
        return None;
    }

    let existing: Option<(i64, String)> = sqlx::query_as(
        "SELECT id, serial_number FROM devices WHERE serial_number = ? AND is_active = 1",
    )
    .bind(sn)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten();

    if let Some((id, serial_number)) = existing {
        let _ = sqlx::query(
            "UPDATE devices
             SET last_heartbeat_at = datetime('now', 'localtime'),
                 adms_push_version = CASE WHEN ? != '' THEN ? ELSE adms_push_version END
             WHERE id = ?",
        )
        .bind(pushver.unwrap_or(""))
        .bind(pushver.unwrap_or(""))
        .bind(id)
        .execute(pool)
        .await;
        return Some(AdmsDeviceRow { id, serial_number });
    }

    // Kiểm tra cài đặt tự động đăng ký máy ADMS mới
    let auto_reg: Option<(String,)> =
        sqlx::query_as("SELECT value FROM settings WHERE key = 'adms_auto_register'")
            .fetch_optional(pool)
            .await
            .ok()
            .flatten();
    let enabled = auto_reg
        .map(|(v,)| v == "true" || v == "1")
        .unwrap_or(false);
    if !enabled {
        return None;
    }

    let name = format!("ADMS {}", sn);
    let insert_res = sqlx::query(
        "INSERT INTO devices (name, host, port, comm_key, driver_type, is_active, serial_number, connection_mode, last_heartbeat_at, adms_push_version)
         VALUES (?, ?, 4370, 0, 'zkteco', 1, ?, 'adms', datetime('now', 'localtime'), ?)",
    )
    .bind(&name)
    .bind(sn)
    .bind(sn)
    .bind(pushver.unwrap_or(""))
    .execute(pool)
    .await;

    match insert_res {
        Ok(r) => Some(AdmsDeviceRow {
            id: r.last_insert_rowid(),
            serial_number: sn.to_string(),
        }),
        Err(_) => None,
    }
}

pub async fn queue_adms_command(
    pool: &SqlitePool,
    device_id: i64,
    serial_number: &str,
    command_text: &str,
) -> Result<i64, sqlx::Error> {
    let res = sqlx::query(
        "INSERT INTO adms_commands (device_id, serial_number, command_text, status)
         VALUES (?, ?, ?, 'pending')",
    )
    .bind(device_id)
    .bind(serial_number.trim())
    .bind(command_text)
    .execute(pool)
    .await?;
    Ok(res.last_insert_rowid())
}

async fn adms_cdata_get(
    State(state): State<AppState>,
    Query(q): Query<AdmsQuery>,
) -> impl IntoResponse {
    let sn = q.sn.as_deref().unwrap_or("").trim();
    if sn.is_empty() {
        return (StatusCode::BAD_REQUEST, "ERROR: Missing SN").into_response();
    }

    let pool = state.get_pool().await;
    if resolve_adms_device(&pool, sn, q.pushver.as_deref())
        .await
        .is_none()
    {
        tracing::warn!("ADMS: Từ chối thiết bị chưa khai báo SN={}", sn);
        return (StatusCode::UNAUTHORIZED, "UNKNOWN DEVICE").into_response();
    }

    let body = format!(
        "GET OPTION FROM: {}\n\
         ATTLOGStamp=0\n\
         OPERLOGStamp=0\n\
         ATTPHOTOStamp=None\n\
         ErrorDelay=30\n\
         Delay=10\n\
         TransTimes=00:00;14:05\n\
         TransInterval=1\n\
         TransFlag=TransData AttLog\tOpLog\tEnrollUser\tChgUser\tEnrollFP\tChgFP\n\
         Realtime=1\n\
         Encrypt=0\n",
        sn
    );
    (StatusCode::OK, body).into_response()
}

fn map_verify_mode(code: &str) -> String {
    match code.trim() {
        "0" => "Mật khẩu".to_string(),
        "1" => "Vân tay".to_string(),
        "2" => "Thẻ".to_string(),
        "15" => "Khuôn mặt".to_string(),
        other if !other.is_empty() => other.to_string(),
        _ => "ADMS".to_string(),
    }
}

fn parse_kv_tab_line(line: &str) -> Vec<(&str, &str)> {
    line.split('\t')
        .filter_map(|part| part.split_once('='))
        .map(|(k, v)| (k.trim(), v.trim()))
        .collect()
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.len() % 4 != 0 {
        return None;
    }
    let val = |b: u8| -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.chunks_exact(4) {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

async fn adms_cdata_post(
    State(state): State<AppState>,
    Query(q): Query<AdmsQuery>,
    body: String,
) -> impl IntoResponse {
    let sn = q.sn.as_deref().unwrap_or("").trim();
    if sn.is_empty() {
        return (StatusCode::BAD_REQUEST, "ERROR: Missing SN").into_response();
    }

    let pool = state.get_pool().await;
    let Some(dev) = resolve_adms_device(&pool, sn, q.pushver.as_deref()).await else {
        return (StatusCode::UNAUTHORIZED, "UNKNOWN DEVICE").into_response();
    };

    let table = q.table.as_deref().unwrap_or("").trim().to_uppercase();
    if table == "ATTLOG" {
        let mut fetched = 0usize;
        let mut inserted = 0usize;
        for line in body.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 2 {
                continue;
            }
            let emp_code = cols[0].trim();
            let punch_time = cols[1].trim();
            if emp_code.is_empty() || punch_time.is_empty() {
                continue;
            }
            let verify_mode = map_verify_mode(cols.get(3).copied().unwrap_or(""));
            fetched += 1;

            if let Ok(r) = sqlx::query(
                "INSERT OR IGNORE INTO attendance_logs (emp_code, device_id, punch_time, verify_mode, is_manual, note)
                 VALUES (?, ?, ?, ?, 0, 'ADMS')",
            )
            .bind(emp_code)
            .bind(dev.id)
            .bind(punch_time)
            .bind(&verify_mode)
            .execute(&pool)
            .await
            {
                if r.rows_affected() > 0 {
                    inserted += 1;
                }
            }
        }

        let _ = sqlx::query(
            "UPDATE devices SET last_sync_at = datetime('now', 'localtime') WHERE id = ?",
        )
        .bind(dev.id)
        .execute(&pool)
        .await;

        let _ = sqlx::query(
            "INSERT INTO sync_histories (device_id, sync_type, triggered_by, status, records_fetched, records_inserted, message)
             VALUES (?, 'logs', 'scheduler', 'success', ?, ?, ?)",
        )
        .bind(dev.id)
        .bind(fetched as i64)
        .bind(inserted as i64)
        .bind(format!("ADMS Push ({}): {} lượt, {} mới", dev.serial_number, fetched, inserted))
        .execute(&pool)
        .await;

        return (StatusCode::OK, format!("OK: {}", fetched)).into_response();
    }

    if table == "OPERLOG" || table == "USERINFO" || table == "FINGERTMP" {
        let mut processed = 0usize;
        for line in body.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if let Some(rest) = line.strip_prefix("USER ") {
                let kvs = parse_kv_tab_line(rest);
                let get_k = |key: &str| -> &str {
                    kvs.iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(key))
                        .map(|(_, v)| *v)
                        .unwrap_or("")
                };
                let emp_code = get_k("PIN");
                if emp_code.is_empty() {
                    continue;
                }
                let full_name = {
                    let n = get_k("Name");
                    if n.is_empty() { emp_code } else { n }
                };
                let full_name_ascii = to_vietnamese_ascii(full_name);
                let privilege: i64 = get_k("Pri").parse().unwrap_or(0);
                let password = get_k("Passwd");
                let card = get_k("Card");

                let _ = sqlx::query(
                    "INSERT INTO employees (emp_code, full_name, full_name_ascii, device_privilege, device_password, card_number, status)
                     VALUES (?, ?, ?, ?, ?, ?, 'active')
                     ON CONFLICT(emp_code) DO UPDATE SET
                       full_name = CASE WHEN excluded.full_name != '' THEN excluded.full_name ELSE employees.full_name END,
                       full_name_ascii = CASE WHEN excluded.full_name != '' THEN excluded.full_name_ascii ELSE employees.full_name_ascii END,
                       device_privilege = excluded.device_privilege,
                       device_password = CASE WHEN excluded.device_password != '' THEN excluded.device_password ELSE employees.device_password END,
                       card_number = CASE WHEN excluded.card_number != '' THEN excluded.card_number ELSE employees.card_number END,
                       deleted_at = NULL,
                       updated_at = datetime('now', 'localtime')",
                )
                .bind(emp_code)
                .bind(full_name)
                .bind(&full_name_ascii)
                .bind(privilege)
                .bind(password)
                .bind(card)
                .execute(&pool)
                .await;
                processed += 1;
            } else if let Some(rest) = line.strip_prefix("FP ") {
                let kvs = parse_kv_tab_line(rest);
                let get_k = |key: &str| -> &str {
                    kvs.iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(key))
                        .map(|(_, v)| *v)
                        .unwrap_or("")
                };
                let emp_code = get_k("PIN");
                let fid: i64 = get_k("FID").parse().unwrap_or(-1);
                let valid: i64 = get_k("Valid").parse().unwrap_or(1);
                let tmp_b64 = get_k("TMP");
                if emp_code.is_empty() || !(0..=9).contains(&fid) || tmp_b64.is_empty() {
                    continue;
                }
                if let Some(bytes) = decode_base64(tmp_b64) {
                    let _ = sqlx::query(
                        "INSERT INTO employee_fingerprints (emp_code, finger_index, template_data, valid, updated_at)
                         VALUES (?, ?, ?, ?, datetime('now', 'localtime'))
                         ON CONFLICT(emp_code, finger_index) DO UPDATE SET
                           template_data = excluded.template_data,
                           valid = excluded.valid,
                           updated_at = datetime('now', 'localtime')",
                    )
                    .bind(emp_code)
                    .bind(fid)
                    .bind(&bytes)
                    .bind(valid)
                    .execute(&pool)
                    .await;
                    processed += 1;
                }
            }
        }
        return (StatusCode::OK, format!("OK: {}", processed)).into_response();
    }

    tracing::debug!("ADMS: Nhận table={} từ SN={} ({} bytes)", table, sn, body.len());
    (StatusCode::OK, "OK").into_response()
}

async fn adms_getrequest(
    State(state): State<AppState>,
    Query(q): Query<AdmsQuery>,
) -> impl IntoResponse {
    let sn = q.sn.as_deref().unwrap_or("").trim();
    if sn.is_empty() {
        return (StatusCode::BAD_REQUEST, "ERROR: Missing SN").into_response();
    }

    let pool = state.get_pool().await;
    let Some(dev) = resolve_adms_device(&pool, sn, q.pushver.as_deref()).await else {
        return (StatusCode::UNAUTHORIZED, "UNKNOWN DEVICE").into_response();
    };

    let next_cmd: Option<(i64, String)> = sqlx::query_as(
        "SELECT id, command_text FROM adms_commands
         WHERE device_id = ? AND status = 'pending'
         ORDER BY id ASC LIMIT 1",
    )
    .bind(dev.id)
    .fetch_optional(&pool)
    .await
    .ok()
    .flatten();

    if let Some((cmd_id, cmd_text)) = next_cmd {
        let _ = sqlx::query("UPDATE adms_commands SET status = 'sent' WHERE id = ?")
            .bind(cmd_id)
            .execute(&pool)
            .await;
        return (StatusCode::OK, format!("C:{}:{}", cmd_id, cmd_text)).into_response();
    }

    (StatusCode::OK, "OK").into_response()
}

async fn adms_devicecmd(
    State(state): State<AppState>,
    Query(q): Query<AdmsQuery>,
    body: String,
) -> impl IntoResponse {
    let sn = q.sn.as_deref().unwrap_or("").trim();
    if sn.is_empty() {
        return (StatusCode::BAD_REQUEST, "ERROR: Missing SN").into_response();
    }

    let pool = state.get_pool().await;
    if resolve_adms_device(&pool, sn, q.pushver.as_deref())
        .await
        .is_none()
    {
        return (StatusCode::UNAUTHORIZED, "UNKNOWN DEVICE").into_response();
    }

    for line in body.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let mut cmd_id: Option<i64> = None;
        let mut ret_code: Option<i64> = None;
        for part in line.split('&') {
            if let Some((k, v)) = part.split_once('=') {
                if k.eq_ignore_ascii_case("ID") {
                    cmd_id = v.trim().parse().ok();
                } else if k.eq_ignore_ascii_case("Return") {
                    ret_code = v.trim().parse().ok();
                }
            }
        }
        if let Some(id) = cmd_id {
            let code = ret_code.unwrap_or(0);
            let status = if code == 0 { "ack" } else { "error" };
            let _ = sqlx::query(
                "UPDATE adms_commands
                 SET status = ?, return_code = ?, ack_at = datetime('now', 'localtime')
                 WHERE id = ?",
            )
            .bind(status)
            .bind(code)
            .bind(id)
            .execute(&pool)
            .await;
        }
    }

    (StatusCode::OK, "OK").into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_db;
    use crate::server::build_app;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    #[tokio::test]
    async fn test_adms_handshake_attlog_operlog_and_commands() {
        let pool = init_db(":memory:").await.unwrap();
        sqlx::query(
            "INSERT INTO devices (name, host, port, comm_key, driver_type, is_active, serial_number, connection_mode)
             VALUES ('MCC ADMS', '192.168.1.201', 4370, 0, 'zkteco', 1, 'SN123456', 'adms')",
        )
        .execute(&pool)
        .await
        .unwrap();

        let state = AppState::new(pool.clone(), "test-secret".to_string());
        let app = build_app(state);

        // 1. Handshake GET /iclock/cdata
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/iclock/cdata?SN=SN123456&options=all&pushver=2.4.1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        // 2. Push ATTLOG
        let att_body = "101\t2026-12-05 08:01:00\t0\t1\n102\t2026-12-05 08:05:00\t0\t15\n";
        let res2 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/iclock/cdata?SN=SN123456&table=ATTLOG")
                    .body(Body::from(att_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res2.status(), StatusCode::OK);

        let log_cnt: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM attendance_logs")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(log_cnt.0, 2);

        // 3. Push OPERLOG (USER + FP)
        let op_body = "USER PIN=101\tName=Nguyen Van A\tPri=0\tCard=12345\nFP PIN=101\tFID=0\tValid=1\tTMP=AQIDBA==\n";
        let res3 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/iclock/cdata?SN=SN123456&table=OPERLOG")
                    .body(Body::from(op_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res3.status(), StatusCode::OK);

        let emp_name: (String,) =
            sqlx::query_as("SELECT full_name FROM employees WHERE emp_code = '101'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(emp_name.0, "Nguyen Van A");

        let fp_cnt: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM employee_fingerprints WHERE emp_code = '101'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(fp_cnt.0, 1);

        // 4. Queue command -> getrequest -> devicecmd
        let cmd_id = queue_adms_command(&pool, 1, "SN123456", "CHECK")
            .await
            .unwrap();
        let res4 = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/iclock/getrequest?SN=SN123456")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res4.status(), StatusCode::OK);

        let res5 = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/iclock/devicecmd?SN=SN123456")
                    .body(Body::from(format!("ID={}&Return=0\n", cmd_id)))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res5.status(), StatusCode::OK);

        let cmd_status: (String,) =
            sqlx::query_as("SELECT status FROM adms_commands WHERE id = ?")
                .bind(cmd_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(cmd_status.0, "ack");
    }
}
