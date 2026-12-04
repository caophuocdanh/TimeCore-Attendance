use super::{AttendanceDeviceDriver, DeviceConfig, DeviceEmployee, DeviceInfo, DeviceLog};
use anyhow::{bail, Result};
use async_trait::async_trait;

pub struct DahuaDriver {
    cfg: DeviceConfig,
    connected: bool,
}

impl DahuaDriver {
    pub fn new(cfg: DeviceConfig) -> Self {
        Self { cfg, connected: false }
    }
}

#[async_trait]
impl AttendanceDeviceDriver for DahuaDriver {
    async fn connect(&mut self) -> Result<()> {
        self.connected = true;
        Ok(())
    }
    async fn disconnect(&mut self) -> Result<()> {
        self.connected = false;
        Ok(())
    }
    fn is_connected(&self) -> bool {
        self.connected
    }
    async fn test_connection(&mut self) -> Result<DeviceInfo> {
        bail!("Driver Dahua ({}:{}) đang ở chế độ khung chờ nâng cấp.", self.cfg.host, self.cfg.port)
    }
    async fn fetch_employees(&mut self) -> Result<Vec<DeviceEmployee>> {
        bail!("Driver Dahua chưa được kích hoạt tải nhân viên.")
    }
    async fn push_employees(&mut self, _employees: &[DeviceEmployee]) -> Result<usize> {
        bail!("Driver Dahua chưa được kích hoạt đồng bộ nhân viên.")
    }
    async fn delete_user(&mut self, _emp_code: &str) -> Result<()> {
        bail!("Driver Dahua chưa được kích hoạt xóa nhân viên.")
    }
    async fn fetch_logs(&mut self) -> Result<Vec<DeviceLog>> {
        bail!("Driver Dahua chưa được kích hoạt tải công.")
    }
    async fn sync_time(&mut self) -> Result<String> {
        bail!("Driver Dahua chưa được kích hoạt đồng bộ giờ.")
    }
}
