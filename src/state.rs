use crate::device_driver::manager::DeviceConnectionManager;
use sqlx::SqlitePool;
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Clone)]
pub struct AppState {
    pub pool: Arc<RwLock<SqlitePool>>,
    pub jwt_secret: String,
    pub device_manager: DeviceConnectionManager,
}

impl AppState {
    pub fn new(pool: SqlitePool, jwt_secret: String) -> Self {
        Self {
            pool: Arc::new(RwLock::new(pool)),
            jwt_secret,
            device_manager: DeviceConnectionManager::new(),
        }
    }

    pub async fn get_pool(&self) -> SqlitePool {
        self.pool.read().await.clone()
    }
}
