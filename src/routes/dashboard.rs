use crate::auth::AuthUser;
use crate::device_driver::manager::DeviceConnectionManager;
use crate::routes::devices::{list_devices_with_status, DeviceWithStatusDto};
use crate::routes::reports::split_in_out;
use crate::routes::settings::load_settings_map;
use crate::state::AppState;
use axum::{extract::State, http::StatusCode, routing::get, Json, Router};
use chrono::{Duration, Local};
use serde::Serialize;
use sqlx::FromRow;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub struct ChartDay {
    pub date: String,
    pub label: String,
    pub punch_count: i64,
    pub emp_count: i64,
}

#[derive(Serialize, FromRow)]
pub struct RecentLogItem {
    pub emp_code: String,
    pub full_name: String,
    pub department: String,
    pub punch_time: String,
    pub device_name: String,
}

#[derive(Serialize)]
pub struct MissingInOutItem {
    pub emp_code: String,
    pub full_name: String,
    pub department: String,
    pub in_count: usize,
    pub out_count: usize,
    pub status_text: String,
}

#[derive(Serialize, FromRow)]
pub struct SyncErrorItem {
    pub device_name: String,
    pub sync_type: String,
    pub message: String,
    pub created_at: String,
}

#[derive(Serialize)]
pub struct DashboardSummary {
    pub total_devices: i64,
    pub active_devices: i64,
    pub online_devices: usize,
    pub total_employees: i64,
    pub active_employees: i64,
    pub total_departments: i64,
    pub today_punches: i64,
    pub today_employees_punched: i64,
    pub split_time: String,
    pub auto_sync_label: String,
    pub auto_backup_label: String,
    pub chart_7_days: Vec<ChartDay>,
    pub recent_logs: Vec<RecentLogItem>,
    pub missing_today: Vec<MissingInOutItem>,
    pub recent_errors: Vec<SyncErrorItem>,
    pub device_statuses: Vec<DeviceWithStatusDto>,
}

pub fn router() -> Router<AppState> {
    Router::new().route("/api/dashboard/summary", get(get_summary))
}

pub async fn build_dashboard_summary(
    pool: &sqlx::SqlitePool,
    manager: &DeviceConnectionManager,
) -> anyhow::Result<DashboardSummary> {
    let settings = load_settings_map(pool).await.unwrap_or_default();
    let split_time = settings
        .get("split_time")
        .cloned()
        .unwrap_or_else(|| "12:00".to_string());

    let auto_sync_on = settings
        .get("auto_sync_enabled")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);
    let auto_sync_label = if auto_sync_on {
        let mode = settings.get("auto_sync_mode").map(|s| s.as_str()).unwrap_or("interval");
        if mode == "fixed_times" {
            format!("Bật ({})", settings.get("auto_sync_fixed_times").cloned().unwrap_or_default())
        } else {
            format!("Bật ({} phút/lần)", settings.get("auto_sync_interval_minutes").cloned().unwrap_or_else(|| "30".to_string()))
        }
    } else {
        "Đang tắt".to_string()
    };

    let auto_backup_on = settings
        .get("auto_backup_device_enabled")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);
    let auto_backup_label = if auto_backup_on {
        format!("Bật ({} hàng ngày)", settings.get("auto_backup_device_time").cloned().unwrap_or_else(|| "23:00".to_string()))
    } else {
        "Đang tắt".to_string()
    };

    let (total_devices, active_devices): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(CASE WHEN is_active = 1 THEN 1 ELSE 0 END), 0) FROM devices",
    )
    .fetch_one(pool)
    .await?;

    let (total_employees, active_employees): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(CASE WHEN status = 'active' THEN 1 ELSE 0 END), 0) FROM employees WHERE is_deleted = 0",
    )
    .fetch_one(pool)
    .await?;

    let (total_departments,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM departments")
        .fetch_one(pool)
        .await?;

    let today = Local::now().date_naive();
    let today_str = today.format("%Y-%m-%d").to_string();
    let from_today = format!("{} 00:00:00", today_str);
    let to_today = format!("{} 23:59:59", today_str);

    let (today_punches, today_employees_punched): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COUNT(DISTINCT emp_code) FROM attendance_logs WHERE punch_time >= ? AND punch_time <= ?",
    )
    .bind(&from_today)
    .bind(&to_today)
    .fetch_one(pool)
    .await?;

    // Biểu đồ 7 ngày gần nhất
    let mut chart_7_days = Vec::with_capacity(7);
    for i in (0..7).rev() {
        let d = today - Duration::days(i);
        let ds = d.format("%Y-%m-%d").to_string();
        let (p_cnt, e_cnt): (i64, i64) = sqlx::query_as(
            "SELECT COUNT(*), COUNT(DISTINCT emp_code) FROM attendance_logs WHERE punch_time >= ? AND punch_time <= ?",
        )
        .bind(format!("{} 00:00:00", ds))
        .bind(format!("{} 23:59:59", ds))
        .fetch_one(pool)
        .await?;
        chart_7_days.push(ChartDay {
            date: ds,
            label: d.format("%d/%m").to_string(),
            punch_count: p_cnt,
            emp_count: e_cnt,
        });
    }

    let recent_logs = sqlx::query_as::<_, RecentLogItem>(
        "SELECT l.emp_code,
                COALESCE(e.full_name, l.emp_code) AS full_name,
                COALESCE(dpt.name, e.department, '') AS department,
                l.punch_time,
                COALESCE(d.name, 'Nhập tay') AS device_name
         FROM attendance_logs l
         LEFT JOIN employees e ON e.emp_code = l.emp_code
         LEFT JOIN departments dpt ON dpt.id = e.department_id
         LEFT JOIN devices d ON d.id = l.device_id
         ORDER BY l.punch_time DESC
         LIMIT 10",
    )
    .fetch_all(pool)
    .await?;

    // Cảnh báo nhân viên chấm công thiếu lượt (chỉ có Vào hoặc chỉ có Ra hôm nay)
    let today_logs: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT l.emp_code, COALESCE(e.full_name, l.emp_code), COALESCE(dpt.name, e.department, ''), l.punch_time
         FROM attendance_logs l
         LEFT JOIN employees e ON e.emp_code = l.emp_code
         LEFT JOIN departments dpt ON dpt.id = e.department_id
         WHERE l.punch_time >= ? AND l.punch_time <= ?
         ORDER BY l.punch_time ASC",
    )
    .bind(&from_today)
    .bind(&to_today)
    .fetch_all(pool)
    .await?;

    let mut grouped: BTreeMap<String, (String, String, Vec<String>)> = BTreeMap::new();
    for (code, name, dept, pt) in today_logs {
        grouped
            .entry(code)
            .or_insert_with(|| (name, dept, Vec::new()))
            .2
            .push(pt);
    }

    let mut missing_today = Vec::new();
    for (code, (name, dept, times)) in grouped {
        let (ins, outs) = split_in_out(&times, &split_time);
        if (ins.is_empty() && !outs.is_empty()) || (!ins.is_empty() && outs.is_empty()) {
            let status_text = if outs.is_empty() {
                "Thiếu giờ Ra".to_string()
            } else {
                "Thiếu giờ Vào".to_string()
            };
            missing_today.push(MissingInOutItem {
                emp_code: code,
                full_name: name,
                department: dept,
                in_count: ins.len(),
                out_count: outs.len(),
                status_text,
            });
        }
    }

    let device_statuses = list_devices_with_status(pool, manager).await.unwrap_or_default();
    let online_devices = device_statuses
        .iter()
        .filter(|d| d.online_status == "online")
        .count();

    let recent_errors = sqlx::query_as::<_, SyncErrorItem>(
        "SELECT COALESCE(d.name, 'Thiết bị') AS device_name, h.sync_type, h.message, h.created_at
         FROM sync_histories h
         LEFT JOIN devices d ON d.id = h.device_id
         WHERE h.status = 'error'
         ORDER BY h.id DESC
         LIMIT 5",
    )
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    Ok(DashboardSummary {
        total_devices,
        active_devices,
        online_devices,
        total_employees,
        active_employees,
        total_departments,
        today_punches,
        today_employees_punched,
        split_time,
        auto_sync_label,
        auto_backup_label,
        chart_7_days,
        recent_logs,
        missing_today,
        recent_errors,
        device_statuses,
    })
}

async fn get_summary(
    State(state): State<AppState>,
    _auth: AuthUser,
) -> Result<Json<DashboardSummary>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let summary = build_dashboard_summary(&pool, &state.device_manager)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
    Ok(Json(summary))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_db;

    #[tokio::test]
    async fn test_dashboard_summary_and_missing_inout() {
        let pool = init_db(":memory:").await.unwrap();
        let today = Local::now().format("%Y-%m-%d").to_string();
        sqlx::query("INSERT INTO employees (emp_code, full_name) VALUES ('101', 'An'), ('102', 'Bình')")
            .execute(&pool)
            .await
            .unwrap();
        // 101 chỉ có Vào 08:00 -> thiếu Ra
        // 102 có cả Vào 08:00 và Ra 17:30 -> đủ
        sqlx::query("INSERT INTO attendance_logs (emp_code, punch_time) VALUES ('101', ?), ('102', ?), ('102', ?)")
            .bind(format!("{} 08:00:00", today))
            .bind(format!("{} 08:05:00", today))
            .bind(format!("{} 17:30:00", today))
            .execute(&pool)
            .await
            .unwrap();

        let mgr = DeviceConnectionManager::new();
        let summary = build_dashboard_summary(&pool, &mgr).await.unwrap();
        assert_eq!(summary.total_employees, 2);
        assert_eq!(summary.today_punches, 3);
        assert_eq!(summary.chart_7_days.len(), 7);
        assert_eq!(summary.missing_today.len(), 1);
        assert_eq!(summary.missing_today[0].emp_code, "101");
        assert_eq!(summary.missing_today[0].status_text, "Thiếu giờ Ra");
    }
}
