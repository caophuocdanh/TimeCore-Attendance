pub mod dahua;
pub mod hikvision;
pub mod manager;
pub mod mock;
pub mod zkteco;

use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DriverType {
    Zkteco,
    Hikvision,
    Dahua,
    Mock,
}

impl DriverType {
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "hikvision" => Self::Hikvision,
            "dahua" => Self::Dahua,
            "mock" => Self::Mock,
            _ => Self::Zkteco,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Zkteco => "zkteco",
            Self::Hikvision => "hikvision",
            Self::Dahua => "dahua",
            Self::Mock => "mock",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeviceConfig {
    pub id: i64,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub comm_key: i32,
    pub driver_type: DriverType,
}

impl DeviceConfig {
    pub fn signature(&self) -> String {
        format!(
            "{}:{}:{}:{}",
            self.driver_type.as_str(),
            self.host,
            self.port,
            self.comm_key
        )
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub online: bool,
    pub device_time: Option<String>,
    pub message: String,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub serial_number: Option<String>,
    #[serde(default)]
    pub firmware_version: Option<String>,
    #[serde(default)]
    pub platform: Option<String>,
    #[serde(default)]
    pub user_count: Option<u32>,
    #[serde(default)]
    pub fp_count: Option<u32>,
    #[serde(default)]
    pub log_count: Option<u32>,
    #[serde(default)]
    pub user_capacity: Option<u32>,
    #[serde(default)]
    pub fp_capacity: Option<u32>,
    #[serde(default)]
    pub log_capacity: Option<u32>,
    #[serde(default)]
    pub produce_date: Option<String>,
    #[serde(default)]
    pub ip_address: Option<String>,
    #[serde(default)]
    pub mac_address: Option<String>,
    #[serde(default)]
    pub oem_vendor: Option<String>,
    #[serde(default)]
    pub zkfp_version: Option<String>,
    #[serde(default)]
    pub device_type: Option<String>,
    #[serde(default)]
    pub lock_enabled: Option<bool>,
    #[serde(default)]
    pub rf_card_enabled: Option<bool>,
    #[serde(default)]
    pub sms_enabled: Option<bool>,
    #[serde(default)]
    pub usb_disk_enabled: Option<bool>,
    #[serde(default)]
    pub usb_client_enabled: Option<bool>,
    #[serde(default)]
    pub remote_id_enabled: Option<bool>,
    #[serde(default)]
    pub face_enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceFingerprint {
    pub finger_index: u8,
    pub template_data: Vec<u8>,
    pub valid: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceEmployee {
    pub emp_code: String,
    pub full_name: String,
    pub privilege: u8,
    pub card_number: String,
    pub password: String,
    pub fingerprints: Vec<DeviceFingerprint>,
    pub photo_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceLog {
    pub emp_code: String,
    pub punch_time: String, // YYYY-MM-DD HH:MM:SS
    pub verify_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushSyncOptions {
    #[serde(default = "default_true")]
    pub sync_name: bool,
    #[serde(default = "default_true")]
    pub sync_privilege: bool,
    #[serde(default = "default_true")]
    pub sync_card: bool,
    #[serde(default = "default_true")]
    pub sync_password: bool,
    #[serde(default = "default_true")]
    pub sync_fingerprints: bool,
}

fn default_true() -> bool {
    true
}

impl Default for PushSyncOptions {
    fn default() -> Self {
        Self {
            sync_name: true,
            sync_privilege: true,
            sync_card: true,
            sync_password: true,
            sync_fingerprints: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeviceRawBackup {
    pub user_dat: Vec<u8>,
    pub template_fp: Vec<u8>,
    pub attlog_dat: Vec<u8>,
    pub employees: Vec<DeviceEmployee>,
    pub log_count: usize,
}

/// Mã hóa danh sách DeviceEmployee thành file binary `user.dat` (72 bytes/user) & `template.fp10.1` chuẩn ZKTeco
pub fn encode_zk_usb_user_and_fp(employees: &[DeviceEmployee]) -> (Vec<u8>, Vec<u8>) {
    let mut user_dat = Vec::with_capacity(employees.len() * 72);
    let mut template_fp = Vec::new();

    for (idx, emp) in employees.iter().enumerate() {
        let uid = (idx + 1) as u16;
        let mut rec = [0u8; 72];
        rec[0..2].copy_from_slice(&uid.to_le_bytes());
        rec[2] = emp.privilege;
        write_fixed_str(&mut rec[3..11], &emp.password);
        write_fixed_str(&mut rec[11..35], &emp.full_name);
        let card_u32 = emp.card_number.trim().parse::<u32>().unwrap_or(0);
        rec[35..39].copy_from_slice(&card_u32.to_le_bytes());
        rec[39] = 1; // group = 1
        write_fixed_str(&mut rec[48..57], &emp.emp_code);
        user_dat.extend_from_slice(&rec);

        for fp in &emp.fingerprints {
            let total_len = (6 + fp.template_data.len()) as u16;
            template_fp.extend_from_slice(&total_len.to_le_bytes());
            template_fp.extend_from_slice(&uid.to_le_bytes());
            template_fp.push(fp.finger_index);
            template_fp.push(fp.valid);
            template_fp.extend_from_slice(&fp.template_data);
        }
    }
    (user_dat, template_fp)
}

/// Giải mã file `user.dat` và `template.fp10.1` chuẩn ZKTeco thành danh sách DeviceEmployee
pub fn decode_zk_usb_user_and_fp(user_dat: &[u8], template_fp: &[u8]) -> Vec<DeviceEmployee> {
    let mut fp_map: std::collections::HashMap<u16, Vec<DeviceFingerprint>> = std::collections::HashMap::new();
    let mut pos = 0usize;
    while pos + 6 <= template_fp.len() {
        let size = u16::from_le_bytes([template_fp[pos], template_fp[pos + 1]]) as usize;
        if size < 6 || pos + size > template_fp.len() {
            break;
        }
        let uid = u16::from_le_bytes([template_fp[pos + 2], template_fp[pos + 3]]);
        let finger_index = template_fp[pos + 4];
        let valid = template_fp[pos + 5];
        let template_data = template_fp[pos + 6..pos + size].to_vec();
        if finger_index <= 9 && !template_data.is_empty() {
            fp_map.entry(uid).or_default().push(DeviceFingerprint {
                finger_index,
                template_data,
                valid,
            });
        }
        pos += size;
    }

    let mut employees = Vec::new();
    if user_dat.len() % 72 == 0 {
        for rec in user_dat.chunks_exact(72) {
            let uid = u16::from_le_bytes([rec[0], rec[1]]);
            let privilege = rec[2];
            let password = trim_fixed_str(&rec[3..11]);
            let full_name = trim_fixed_str(&rec[11..35]);
            let card_val = u32::from_le_bytes([rec[35], rec[36], rec[37], rec[38]]);
            let card_number = if card_val > 0 { card_val.to_string() } else { String::new() };
            let emp_code = trim_fixed_str(&rec[48..57]);
            if !emp_code.is_empty() {
                employees.push(DeviceEmployee {
                    emp_code: emp_code.clone(),
                    full_name: if full_name.is_empty() { emp_code } else { full_name },
                    privilege,
                    card_number,
                    password,
                    fingerprints: fp_map.remove(&uid).unwrap_or_default(),
                    photo_base64: String::new(),
                });
            }
        }
    }
    employees
}

/// Mã hóa danh sách DeviceLog thành file text `1_attlog.dat` chuẩn USB ZKTeco
pub fn encode_zk_usb_attlog(logs: &[DeviceLog]) -> Vec<u8> {
    let mut out = String::new();
    for l in logs {
        // Định dạng chuẩn ZKTeco USB: <PIN>\t<DateTime>\t<Status>\t<Verify>\t<WorkCode>\t<Reserved>\r\n
        out.push_str(&format!("{}\t{}\t0\t1\t0\t0\r\n", l.emp_code, l.punch_time));
    }
    out.into_bytes()
}

fn write_fixed_str(dst: &mut [u8], s: &str) {
    let bytes = s.as_bytes();
    let n = bytes.len().min(dst.len().saturating_sub(1));
    dst[..n].copy_from_slice(&bytes[..n]);
}

fn trim_fixed_str(slice: &[u8]) -> String {
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    String::from_utf8_lossy(&slice[..end]).trim().to_string()
}

#[async_trait]
pub trait AttendanceDeviceDriver: Send + Sync {
    async fn connect(&mut self) -> Result<()>;
    async fn disconnect(&mut self) -> Result<()>;
    fn is_connected(&self) -> bool;
    async fn test_connection(&mut self) -> Result<DeviceInfo>;
    async fn get_device_info(&mut self) -> Result<DeviceInfo> {
        self.test_connection().await
    }
    async fn fetch_employees(&mut self) -> Result<Vec<DeviceEmployee>>;
    async fn push_employees(&mut self, employees: &[DeviceEmployee]) -> Result<usize>;
    async fn push_employees_with_options(
        &mut self,
        employees: &[DeviceEmployee],
        _options: &PushSyncOptions,
    ) -> Result<usize> {
        self.push_employees(employees).await
    }
    async fn delete_user(&mut self, emp_code: &str) -> Result<()>;
    async fn fetch_logs(&mut self) -> Result<Vec<DeviceLog>>;
    async fn fetch_raw_backup(&mut self) -> Result<DeviceRawBackup> {
        let employees = self.fetch_employees().await?;
        let logs = self.fetch_logs().await?;
        let (user_dat, template_fp) = encode_zk_usb_user_and_fp(&employees);
        let attlog_dat = encode_zk_usb_attlog(&logs);
        Ok(DeviceRawBackup {
            user_dat,
            template_fp,
            attlog_dat,
            employees,
            log_count: logs.len(),
        })
    }
    async fn sync_time(&mut self) -> Result<String>;
    async fn sync_time_at(&mut self, custom_time: Option<chrono::NaiveDateTime>) -> Result<String> {
        let _ = custom_time;
        self.sync_time().await
    }
}

pub fn create_driver(cfg: DeviceConfig) -> Box<dyn AttendanceDeviceDriver> {
    match cfg.driver_type {
        DriverType::Zkteco => Box::new(zkteco::ZktecoDriver::new(cfg)),
        DriverType::Hikvision => Box::new(hikvision::HikvisionDriver::new(cfg)),
        DriverType::Dahua => Box::new(dahua::DahuaDriver::new(cfg)),
        DriverType::Mock => Box::new(mock::MockDriver::new(cfg)),
    }
}
