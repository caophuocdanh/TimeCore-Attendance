use crate::device_driver::manager::DeviceConnectionManager;
use crate::routes::backups::backup_all_active_devices;
use crate::routes::devices::sync_all_active_devices;
use crate::routes::settings::load_settings_map;
use chrono::Local;
use sqlx::SqlitePool;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

pub fn spawn_auto_sync_scheduler(
    pool: Arc<RwLock<SqlitePool>>,
    device_manager: DeviceConnectionManager,
) {
    tokio::spawn(async move {
        let mut last_interval_run: Option<Instant> = None;
        let mut last_fixed_minute: String = String::new();
        let mut last_backup_date_hm: String = String::new();
        let mut ticker = tokio::time::interval(Duration::from_secs(20));

        loop {
            ticker.tick().await;
            let p = pool.read().await.clone();
            let Ok(settings) = load_settings_map(&p).await else {
                continue;
            };

            // 1. Tự động tải công theo lịch
            let enabled = settings
                .get("auto_sync_enabled")
                .map(|v| v == "true" || v == "1")
                .unwrap_or(false);
            if enabled {
                let mode = settings
                    .get("auto_sync_mode")
                    .map(|s| s.as_str())
                    .unwrap_or("interval");

                let should_run = if mode == "fixed_times" {
                    let now_hm = Local::now().format("%H:%M").to_string();
                    let fixed_list = settings
                        .get("auto_sync_fixed_times")
                        .map(|s| s.as_str())
                        .unwrap_or("");
                    let matched = fixed_list
                        .split(',')
                        .map(|s| s.trim())
                        .any(|t| !t.is_empty() && t == now_hm);
                    if matched && last_fixed_minute != now_hm {
                        last_fixed_minute = now_hm;
                        true
                    } else {
                        false
                    }
                } else {
                    let mins: u64 = settings
                        .get("auto_sync_interval_minutes")
                        .and_then(|v| v.parse::<u64>().ok())
                        .unwrap_or(30)
                        .max(1);
                    match last_interval_run {
                        None => {
                            last_interval_run = Some(Instant::now());
                            false
                        }
                        Some(prev) => {
                            if prev.elapsed() >= Duration::from_secs(mins * 60) {
                                last_interval_run = Some(Instant::now());
                                true
                            } else {
                                false
                            }
                        }
                    }
                };

                if should_run {
                    tracing::info!("Scheduler: Bắt đầu tự động tải công từ các máy chấm công...");
                    let results = sync_all_active_devices(&p, &device_manager, "scheduler").await;
                    for r in results {
                        tracing::info!("Scheduler [{}]: {} - {}", r.device_name, r.status, r.message);
                    }
                }
            }

            // 2. Tự động Backup User/Data máy chấm công theo lịch
            let backup_enabled = settings
                .get("auto_backup_device_enabled")
                .map(|v| v == "true" || v == "1")
                .unwrap_or(false);
            if backup_enabled {
                let target_hm = settings
                    .get("auto_backup_device_time")
                    .map(|s| s.trim())
                    .unwrap_or("23:00");
                let now = Local::now();
                let now_hm = now.format("%H:%M").to_string();
                let now_key = now.format("%Y-%m-%d %H:%M").to_string();
                if !target_hm.is_empty() && now_hm == target_hm && last_backup_date_hm != now_key {
                    last_backup_date_hm = now_key;
                    tracing::info!("Scheduler: Bắt đầu tự động backup User/Data máy chấm công...");
                    let _ = backup_all_active_devices(&p, &device_manager, "scheduler").await;
                }
            }
        }
    });
}
