use anyhow::Result;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const APP_VERSION: &str = env!("APP_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub db_path: String,
    pub server_port: u16,
    pub jwt_secret: String,
    pub minimize_to_tray_on_close: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            db_path: "data/attendance.db".to_string(),
            server_port: 8080,
            jwt_secret: generate_random_secret(),
            minimize_to_tray_on_close: true,
        }
    }
}

fn generate_random_secret() -> String {
    let mut rng = rand::thread_rng();
    let bytes: [u8; 32] = rng.gen();
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

impl AppConfig {
    pub fn config_file_path() -> PathBuf {
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(dir) = exe_path.parent() {
                // Khi chạy bằng cargo run/test, dùng thư mục hiện tại nếu exe nằm trong target/
                if !dir.ends_with("debug") && !dir.ends_with("release") && !dir.ends_with("deps") {
                    return dir.join("config.json");
                }
            }
        }
        PathBuf::from("config.json")
    }

    pub fn load_or_create(path: &Path) -> Result<Self> {
        if path.exists() {
            let content = std::fs::read_to_string(path)?;
            let cfg: AppConfig = serde_json::from_str(&content)?;
            Ok(cfg)
        } else {
            let cfg = AppConfig::default();
            cfg.save(path)?;
            Ok(cfg)
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let content = serde_json::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }
}
