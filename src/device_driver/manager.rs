use super::{
    create_driver, AttendanceDeviceDriver, DeviceConfig, DeviceEmployee, DeviceInfo, DeviceLog,
    DeviceRawBackup, PushSyncOptions,
};
use anyhow::Result;
use chrono::Local;
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, RwLock};

pub struct ManagedConnection {
    pub driver: Box<dyn AttendanceDeviceDriver>,
    pub last_used_at: Instant,
    pub signature: String,
}

#[derive(Debug, Clone, Default)]
pub struct DeviceRuntimeStatus {
    pub online: Option<bool>,
    pub is_tcp_connected: bool,
    pub last_checked_at: Option<String>,
    pub last_message: String,
}

#[derive(Clone)]
pub struct DeviceConnectionManager {
    connections: Arc<Mutex<HashMap<i64, ManagedConnection>>>,
    statuses: Arc<Mutex<HashMap<i64, DeviceRuntimeStatus>>>,
}

impl Default for DeviceConnectionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceConnectionManager {
    pub fn new() -> Self {
        Self {
            connections: Arc::new(Mutex::new(HashMap::new())),
            statuses: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    async fn record_status(
        &self,
        device_id: i64,
        online: bool,
        is_tcp_connected: bool,
        message: String,
    ) {
        let mut st = self.statuses.lock().await;
        st.insert(
            device_id,
            DeviceRuntimeStatus {
                online: Some(online),
                is_tcp_connected,
                last_checked_at: Some(Local::now().format("%Y-%m-%d %H:%M:%S").to_string()),
                last_message: message,
            },
        );
    }

    async fn ensure_connected<'a>(
        map: &'a mut HashMap<i64, ManagedConnection>,
        cfg: &DeviceConfig,
    ) -> Result<&'a mut ManagedConnection> {
        let sig = cfg.signature();
        let need_new = match map.get(&cfg.id) {
            Some(existing) => existing.signature != sig || !existing.driver.is_connected(),
            None => true,
        };

        if need_new {
            if let Some(mut old) = map.remove(&cfg.id) {
                let _ = old.driver.disconnect().await;
            }
            let mut drv = create_driver(cfg.clone());
            drv.connect().await?;
            map.insert(
                cfg.id,
                ManagedConnection {
                    driver: drv,
                    last_used_at: Instant::now(),
                    signature: sig,
                },
            );
        }

        Ok(map.get_mut(&cfg.id).expect("Connection just inserted"))
    }

    async fn finish_use(
        &self,
        map: &mut HashMap<i64, ManagedConnection>,
        device_id: i64,
        idle_timeout_minutes: u64,
        had_error: bool,
        msg: String,
    ) {
        let still_connected;
        if had_error || idle_timeout_minutes == 0 {
            if let Some(mut entry) = map.remove(&device_id) {
                let _ = entry.driver.disconnect().await;
            }
            still_connected = false;
        } else {
            if let Some(entry) = map.get_mut(&device_id) {
                entry.last_used_at = Instant::now();
            }
            still_connected = map.contains_key(&device_id);
        }
        self.record_status(device_id, !had_error, still_connected, msg)
            .await;
    }

    pub async fn test_connection(
        &self,
        cfg: &DeviceConfig,
        idle_timeout_minutes: u64,
    ) -> Result<DeviceInfo> {
        let mut map = self.connections.lock().await;
        let entry = match Self::ensure_connected(&mut map, cfg).await {
            Ok(e) => e,
            Err(e) => {
                self.record_status(cfg.id, false, false, e.to_string()).await;
                return Err(e);
            }
        };
        let res = entry.driver.test_connection().await;
        let msg = match &res {
            Ok(info) => info.message.clone(),
            Err(e) => e.to_string(),
        };
        self.finish_use(&mut map, cfg.id, idle_timeout_minutes, res.is_err(), msg)
            .await;
        res
    }

    pub async fn get_device_info(
        &self,
        cfg: &DeviceConfig,
        idle_timeout_minutes: u64,
    ) -> Result<DeviceInfo> {
        let mut map = self.connections.lock().await;
        let entry = match Self::ensure_connected(&mut map, cfg).await {
            Ok(e) => e,
            Err(e) => {
                self.record_status(cfg.id, false, false, e.to_string()).await;
                return Err(e);
            }
        };
        let res = entry.driver.get_device_info().await;
        let msg = match &res {
            Ok(info) => info.message.clone(),
            Err(e) => e.to_string(),
        };
        self.finish_use(&mut map, cfg.id, idle_timeout_minutes, res.is_err(), msg)
            .await;
        res
    }

    pub async fn fetch_employees(
        &self,
        cfg: &DeviceConfig,
        idle_timeout_minutes: u64,
    ) -> Result<Vec<DeviceEmployee>> {
        let mut map = self.connections.lock().await;
        let entry = match Self::ensure_connected(&mut map, cfg).await {
            Ok(e) => e,
            Err(e) => {
                self.record_status(cfg.id, false, false, e.to_string()).await;
                return Err(e);
            }
        };
        let res = entry.driver.fetch_employees().await;
        let msg = match &res {
            Ok(list) => format!("Online (tải {} nhân viên)", list.len()),
            Err(e) => e.to_string(),
        };
        self.finish_use(&mut map, cfg.id, idle_timeout_minutes, res.is_err(), msg)
            .await;
        res
    }

    pub async fn push_employees(
        &self,
        cfg: &DeviceConfig,
        employees: &[DeviceEmployee],
        idle_timeout_minutes: u64,
    ) -> Result<usize> {
        self.push_employees_with_options(cfg, employees, &PushSyncOptions::default(), idle_timeout_minutes)
            .await
    }

    pub async fn push_employees_with_options(
        &self,
        cfg: &DeviceConfig,
        employees: &[DeviceEmployee],
        options: &PushSyncOptions,
        idle_timeout_minutes: u64,
    ) -> Result<usize> {
        let mut map = self.connections.lock().await;
        let entry = match Self::ensure_connected(&mut map, cfg).await {
            Ok(e) => e,
            Err(e) => {
                self.record_status(cfg.id, false, false, e.to_string()).await;
                return Err(e);
            }
        };
        let res = entry.driver.push_employees_with_options(employees, options).await;
        let msg = match &res {
            Ok(n) => format!("Online (đẩy {} nhân viên)", n),
            Err(e) => e.to_string(),
        };
        self.finish_use(&mut map, cfg.id, idle_timeout_minutes, res.is_err(), msg)
            .await;
        res
    }

    pub async fn delete_user(
        &self,
        cfg: &DeviceConfig,
        emp_code: &str,
        idle_timeout_minutes: u64,
    ) -> Result<()> {
        let mut map = self.connections.lock().await;
        let entry = match Self::ensure_connected(&mut map, cfg).await {
            Ok(e) => e,
            Err(e) => {
                self.record_status(cfg.id, false, false, e.to_string()).await;
                return Err(e);
            }
        };
        let res = entry.driver.delete_user(emp_code).await;
        let msg = match &res {
            Ok(_) => "Online".to_string(),
            Err(e) => e.to_string(),
        };
        self.finish_use(&mut map, cfg.id, idle_timeout_minutes, res.is_err(), msg)
            .await;
        res
    }

    pub async fn fetch_logs(
        &self,
        cfg: &DeviceConfig,
        idle_timeout_minutes: u64,
    ) -> Result<Vec<DeviceLog>> {
        let mut map = self.connections.lock().await;
        let entry = match Self::ensure_connected(&mut map, cfg).await {
            Ok(e) => e,
            Err(e) => {
                self.record_status(cfg.id, false, false, e.to_string()).await;
                return Err(e);
            }
        };
        let res = entry.driver.fetch_logs().await;
        let msg = match &res {
            Ok(list) => format!("Online (tải {} log)", list.len()),
            Err(e) => e.to_string(),
        };
        self.finish_use(&mut map, cfg.id, idle_timeout_minutes, res.is_err(), msg)
            .await;
        res
    }

    pub async fn fetch_raw_backup(
        &self,
        cfg: &DeviceConfig,
        idle_timeout_minutes: u64,
    ) -> Result<DeviceRawBackup> {
        let mut map = self.connections.lock().await;
        let entry = match Self::ensure_connected(&mut map, cfg).await {
            Ok(e) => e,
            Err(e) => {
                self.record_status(cfg.id, false, false, e.to_string()).await;
                return Err(e);
            }
        };
        let res = entry.driver.fetch_raw_backup().await;
        let msg = match &res {
            Ok(_) => "Online (Backup thành công)".to_string(),
            Err(e) => e.to_string(),
        };
        self.finish_use(&mut map, cfg.id, idle_timeout_minutes, res.is_err(), msg)
            .await;
        res
    }

    pub async fn sync_time(
        &self,
        cfg: &DeviceConfig,
        idle_timeout_minutes: u64,
    ) -> Result<String> {
        self.sync_time_at(cfg, None, idle_timeout_minutes).await
    }

    pub async fn sync_time_at(
        &self,
        cfg: &DeviceConfig,
        custom_time: Option<chrono::NaiveDateTime>,
        idle_timeout_minutes: u64,
    ) -> Result<String> {
        let mut map = self.connections.lock().await;
        let entry = match Self::ensure_connected(&mut map, cfg).await {
            Ok(e) => e,
            Err(e) => {
                self.record_status(cfg.id, false, false, e.to_string()).await;
                return Err(e);
            }
        };
        let res = entry.driver.sync_time_at(custom_time).await;
        let msg = match &res {
            Ok(t) => format!("Online (Đã đồng bộ giờ: {})", t),
            Err(e) => e.to_string(),
        };
        self.finish_use(&mut map, cfg.id, idle_timeout_minutes, res.is_err(), msg)
            .await;
        res
    }

    pub async fn get_status(&self, device_id: i64) -> DeviceRuntimeStatus {
        let map = self.connections.lock().await;
        let is_tcp = map.contains_key(&device_id);
        drop(map);
        let st = self.statuses.lock().await;
        let mut cur = st.get(&device_id).cloned().unwrap_or_default();
        cur.is_tcp_connected = is_tcp;
        cur
    }

    pub async fn get_all_statuses(&self) -> HashMap<i64, DeviceRuntimeStatus> {
        let map = self.connections.lock().await;
        let active_ids: Vec<i64> = map.keys().copied().collect();
        drop(map);
        let mut st = self.statuses.lock().await;
        for (_, v) in st.iter_mut() {
            v.is_tcp_connected = false;
        }
        for id in active_ids {
            st.entry(id).or_default().is_tcp_connected = true;
        }
        st.clone()
    }

    pub async fn close_idle_connections(&self, max_idle: Duration) -> usize {
        let mut map = self.connections.lock().await;
        let expired_ids: Vec<i64> = map
            .iter()
            .filter(|(_, conn)| conn.last_used_at.elapsed() >= max_idle)
            .map(|(id, _)| *id)
            .collect();

        let mut closed = 0;
        for id in expired_ids {
            if let Some(mut conn) = map.remove(&id) {
                let _ = conn.driver.disconnect().await;
                closed += 1;
            }
        }
        drop(map);

        if closed > 0 {
            let mut st = self.statuses.lock().await;
            for (_, v) in st.iter_mut() {
                v.is_tcp_connected = false;
            }
        }
        closed
    }

    pub async fn close_all(&self) {
        let mut map = self.connections.lock().await;
        for (_, mut conn) in map.drain() {
            let _ = conn.driver.disconnect().await;
        }
        let mut st = self.statuses.lock().await;
        for (_, v) in st.iter_mut() {
            v.is_tcp_connected = false;
        }
    }

    pub async fn active_count(&self) -> usize {
        self.connections.lock().await.len()
    }

    pub fn spawn_idle_reaper(self, pool: Arc<RwLock<SqlitePool>>) {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(30));
            loop {
                ticker.tick().await;
                let p = pool.read().await.clone();
                let timeout_mins: u64 = sqlx::query_scalar::<_, String>(
                    "SELECT value FROM settings WHERE key = 'device_idle_timeout_minutes'",
                )
                .fetch_optional(&p)
                .await
                .ok()
                .flatten()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(5);

                if timeout_mins > 0 {
                    let closed = self
                        .close_idle_connections(Duration::from_secs(timeout_mins * 60))
                        .await;
                    if closed > 0 {
                        tracing::info!(
                            "Đã tự động đóng {} kết nối máy chấm công sau {} phút không hoạt động",
                            closed,
                            timeout_mins
                        );
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_driver::DriverType;

    #[tokio::test]
    async fn test_idle_connection_auto_close() {
        let manager = DeviceConnectionManager::new();
        let cfg = DeviceConfig {
            id: 1,
            name: "Máy test".to_string(),
            host: "127.0.0.1".to_string(),
            port: 4370,
            comm_key: 0,
            driver_type: DriverType::Mock,
        };

        let info = manager.test_connection(&cfg, 5).await.unwrap();
        assert!(info.online);
        assert_eq!(manager.active_count().await, 1);

        let st = manager.get_status(1).await;
        assert_eq!(st.online, Some(true));
        assert!(st.is_tcp_connected);

        let closed = manager
            .close_idle_connections(Duration::from_secs(60))
            .await;
        assert_eq!(closed, 0);
        assert_eq!(manager.active_count().await, 1);

        tokio::time::sleep(Duration::from_millis(50)).await;
        let closed = manager
            .close_idle_connections(Duration::from_millis(30))
            .await;
        assert_eq!(closed, 1);
        assert_eq!(manager.active_count().await, 0);

        let st2 = manager.get_status(1).await;
        assert!(!st2.is_tcp_connected);
    }
}
