use super::{
    AttendanceDeviceDriver, DeviceConfig, DeviceEmployee, DeviceFingerprint, DeviceInfo, DeviceLog,
};
use anyhow::Result;
use async_trait::async_trait;
use chrono::Local;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

pub struct MockDriver {
    cfg: DeviceConfig,
    connected: bool,
    pub disconnect_count: Arc<AtomicUsize>,
}

impl MockDriver {
    pub fn new(cfg: DeviceConfig) -> Self {
        Self {
            cfg,
            connected: false,
            disconnect_count: Arc::new(AtomicUsize::new(0)),
        }
    }
}

#[async_trait]
impl AttendanceDeviceDriver for MockDriver {
    async fn connect(&mut self) -> Result<()> {
        self.connected = true;
        Ok(())
    }

    async fn disconnect(&mut self) -> Result<()> {
        if self.connected {
            self.connected = false;
            self.disconnect_count.fetch_add(1, Ordering::SeqCst);
        }
        Ok(())
    }

    fn is_connected(&self) -> bool {
        self.connected
    }

    async fn test_connection(&mut self) -> Result<DeviceInfo> {
        if !self.connected {
            self.connect().await?;
        }
        Ok(DeviceInfo {
            online: true,
            device_time: Some(Local::now().format("%Y-%m-%d %H:%M:%S").to_string()),
            message: format!("Kết nối giả lập thành công tới {} ({})", self.cfg.name, self.cfg.host),
            device_name: Some("Mock Attendance Terminal".to_string()),
            serial_number: Some(format!("MOCK-SN-{:04}", self.cfg.id)),
            firmware_version: Some("Ver 6.60 Mock-FW".to_string()),
            platform: Some("ZMM220_TFT".to_string()),
            user_count: Some(3),
            fp_count: Some(3),
            log_count: Some(3),
            ..Default::default()
        })
    }

    async fn fetch_employees(&mut self) -> Result<Vec<DeviceEmployee>> {
        if !self.connected {
            self.connect().await?;
        }
        // Ảnh đại diện SVG base64 nhỏ gọn để demo hiển thị ảnh nhân viên
        let sample_photo = "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSI2NCIgaGVpZ2h0PSI2NCIgdmlld0JveD0iMCAwIDY0IDY0Ij48cmVjdCB3aWR0aD0iNjQiIGhlaWdodD0iNjQiIGZpbGw9IiMxZDYzYjgiLz48Y2lyY2xlIGN4PSIzMiIgY3k9IjI0IiByPSIxMiIgZmlsbD0iI2ZmZiIvPjxwYXRoIGQ9Ik0xMiA1NmMwLTExIDktMTggMjAtMThzMjAgNyAyMCAxOHoiIGZpbGw9IiNmZmYiLz48L3N2Zz4=";

        Ok(vec![
            DeviceEmployee {
                emp_code: "101".to_string(),
                full_name: "Nguyễn Văn An".to_string(),
                privilege: 14,
                card_number: "00088123".to_string(),
                password: "123456".to_string(),
                fingerprints: vec![
                    DeviceFingerprint {
                        finger_index: 1,
                        template_data: vec![0xAA, 0xBB, 0xCC, 0x01],
                        valid: 1,
                    },
                    DeviceFingerprint {
                        finger_index: 6,
                        template_data: vec![0xAA, 0xBB, 0xCC, 0x06],
                        valid: 1,
                    },
                ],
                photo_base64: sample_photo.to_string(),
            },
            DeviceEmployee {
                emp_code: "102".to_string(),
                full_name: "Trần Thị Bình".to_string(),
                privilege: 0,
                card_number: "00088124".to_string(),
                password: "".to_string(),
                fingerprints: vec![DeviceFingerprint {
                    finger_index: 1,
                    template_data: vec![0x11, 0x22, 0x33, 0x44],
                    valid: 1,
                }],
                photo_base64: "".to_string(),
            },
            DeviceEmployee {
                emp_code: "103".to_string(),
                full_name: "Lê Hoàng Cường".to_string(),
                privilege: 0,
                card_number: "".to_string(),
                password: "9999".to_string(),
                fingerprints: vec![],
                photo_base64: "".to_string(),
            },
        ])
    }

    async fn push_employees(&mut self, employees: &[DeviceEmployee]) -> Result<usize> {
        if !self.connected {
            self.connect().await?;
        }
        Ok(employees.len())
    }

    async fn delete_user(&mut self, _emp_code: &str) -> Result<()> {
        if !self.connected {
            self.connect().await?;
        }
        Ok(())
    }

    async fn fetch_logs(&mut self) -> Result<Vec<DeviceLog>> {
        if !self.connected {
            self.connect().await?;
        }
        let today = Local::now().format("%Y-%m-%d").to_string();
        Ok(vec![
            DeviceLog {
                emp_code: "101".to_string(),
                punch_time: format!("{} 07:55:12", today),
                verify_mode: "Vân tay".to_string(),
            },
            DeviceLog {
                emp_code: "101".to_string(),
                punch_time: format!("{} 11:58:00", today),
                verify_mode: "Vân tay".to_string(),
            },
            DeviceLog {
                emp_code: "101".to_string(),
                punch_time: format!("{} 13:02:10", today),
                verify_mode: "Vân tay".to_string(),
            },
            DeviceLog {
                emp_code: "101".to_string(),
                punch_time: format!("{} 17:32:45", today),
                verify_mode: "Vân tay".to_string(),
            },
            DeviceLog {
                emp_code: "102".to_string(),
                punch_time: format!("{} 08:04:21", today),
                verify_mode: "Thẻ".to_string(),
            },
            DeviceLog {
                emp_code: "102".to_string(),
                punch_time: format!("{} 17:40:00", today),
                verify_mode: "Thẻ".to_string(),
            },
        ])
    }

    async fn sync_time(&mut self) -> Result<String> {
        self.sync_time_at(None).await
    }

    async fn sync_time_at(&mut self, custom_time: Option<chrono::NaiveDateTime>) -> Result<String> {
        if !self.connected {
            self.connect().await?;
        }
        let target = custom_time.unwrap_or_else(|| Local::now().naive_local());
        Ok(target.format("%Y-%m-%d %H:%M:%S").to_string())
    }
}
