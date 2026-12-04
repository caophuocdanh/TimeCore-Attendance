use super::{
    AttendanceDeviceDriver, DeviceConfig, DeviceEmployee, DeviceFingerprint, DeviceInfo, DeviceLog,
    PushSyncOptions,
};
use anyhow::{anyhow, bail, Context, Result};
use async_trait::async_trait;
use chrono::{Local, NaiveDate, NaiveDateTime, NaiveTime};
use std::collections::HashMap;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{lookup_host, TcpStream};
use tokio::time::timeout;

const CMD_CONNECT: u16 = 1000;
const CMD_EXIT: u16 = 1001;
const CMD_ENABLEDEVICE: u16 = 1002;
const CMD_DISABLEDEVICE: u16 = 1003;
const CMD_REFRESHDATA: u16 = 1013;
const CMD_AUTH: u16 = 1102;
const CMD_GET_TIME: u16 = 201;
const CMD_SET_TIME: u16 = 202;
const CMD_DB_RRQ: u16 = 7;
const CMD_USER_WRQ: u16 = 8;
const CMD_USERTEMP_WRQ: u16 = 10;
const CMD_OPTIONS_RRQ: u16 = 11;
const CMD_DELETE_USER: u16 = 18;
const CMD_DELETE_USERTEMP: u16 = 19;
const CMD_GET_FREE_SIZES: u16 = 50;
const CMD_VERSION: u16 = 1100;

const CMD_ACK_OK: u16 = 2000;
const CMD_ACK_ERROR: u16 = 2001;
const CMD_ACK_DATA: u16 = 2002;
const CMD_ACK_UNAUTH: u16 = 2005;

const CMD_PREPARE_DATA: u16 = 1500;
const CMD_DATA: u16 = 1501;
const CMD_FREE_DATA: u16 = 1502;
const CMD_DATA_WRRQ: u16 = 1503;

const FCT_ATTLOG: u8 = 1;
const FCT_FINGERTMP: u8 = 2;
const FCT_USER: u8 = 5;

const IO_TIMEOUT: Duration = Duration::from_secs(10);

pub struct ZktecoDriver {
    cfg: DeviceConfig,
    stream: Option<TcpStream>,
    session_id: u16,
    reply_id: u16,
}

impl ZktecoDriver {
    pub fn new(cfg: DeviceConfig) -> Self {
        Self {
            cfg,
            stream: None,
            session_id: 0,
            reply_id: 0,
        }
    }

    fn calc_checksum(packet: &[u8]) -> u16 {
        let mut sum: u32 = 0;
        let mut i = 0;
        while i + 1 < packet.len() {
            if i != 2 {
                let word = u16::from_le_bytes([packet[i], packet[i + 1]]) as u32;
                sum += word;
                if sum > 0xFFFF {
                    sum = (sum & 0xFFFF) + (sum >> 16);
                }
            }
            i += 2;
        }
        if i < packet.len() {
            sum += packet[i] as u32;
            if sum > 0xFFFF {
                sum = (sum & 0xFFFF) + (sum >> 16);
            }
        }
        while sum > 0xFFFF {
            sum = (sum & 0xFFFF) + (sum >> 16);
        }
        !(sum as u16)
    }

    fn build_tcp_packet(&mut self, cmd: u16, payload: &[u8]) -> Vec<u8> {
        self.reply_id = self.reply_id.wrapping_add(1);
        let mut body = Vec::with_capacity(8 + payload.len());
        body.extend_from_slice(&cmd.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&self.session_id.to_le_bytes());
        body.extend_from_slice(&self.reply_id.to_le_bytes());
        body.extend_from_slice(payload);

        let chksum = Self::calc_checksum(&body);
        body[2..4].copy_from_slice(&chksum.to_le_bytes());

        let mut tcp = Vec::with_capacity(8 + body.len());
        tcp.extend_from_slice(&[0x50, 0x50, 0x82, 0x7D]);
        tcp.extend_from_slice(&(body.len() as u32).to_le_bytes());
        tcp.extend_from_slice(&body);
        tcp
    }

    async fn read_tcp_packet(stream: &mut TcpStream) -> Result<(u16, u16, Vec<u8>)> {
        let mut prefix = [0u8; 8];
        timeout(IO_TIMEOUT, stream.read_exact(&mut prefix))
            .await
            .context("Timeout khi đọc header từ máy chấm công")??;

        if prefix[0..4] != [0x50, 0x50, 0x82, 0x7D] {
            bail!("Gói tin phản hồi từ máy chấm công không đúng chuẩn ZKTeco TCP");
        }
        let length = u32::from_le_bytes([prefix[4], prefix[5], prefix[6], prefix[7]]) as usize;
        if length < 8 || length > 16 * 1024 * 1024 {
            bail!("Độ dài gói tin ZKTeco không hợp lệ: {}", length);
        }

        let mut body = vec![0u8; length];
        timeout(IO_TIMEOUT, stream.read_exact(&mut body))
            .await
            .context("Timeout khi đọc dữ liệu từ máy chấm công")??;

        let cmd = u16::from_le_bytes([body[0], body[1]]);
        let session_id = u16::from_le_bytes([body[4], body[5]]);
        let payload = body[8..].to_vec();
        Ok((cmd, session_id, payload))
    }

    async fn send_command(&mut self, cmd: u16, payload: &[u8]) -> Result<(u16, u16, Vec<u8>)> {
        let pkt = self.build_tcp_packet(cmd, payload);
        let stream = self
            .stream
            .as_mut()
            .ok_or_else(|| anyhow!("Chưa kết nối tới máy chấm công"))?;

        timeout(IO_TIMEOUT, stream.write_all(&pkt))
            .await
            .context("Timeout khi gửi lệnh tới máy chấm công")??;
        Self::read_tcp_packet(stream).await
    }

    fn build_commkey_base(key: i32, session_id: u16) -> [u8; 4] {
        let mut k: u32 = 0;
        let key_u = key as u32;
        for i in 0..32 {
            if (key_u & (1 << i)) != 0 {
                k = (k << 1) | 1;
            } else {
                k <<= 1;
            }
        }
        k = k.wrapping_add(session_id as u32);
        let mut bytes = k.to_le_bytes();
        bytes[0] ^= b'Z';
        bytes[1] ^= b'K';
        bytes[2] ^= b'S';
        bytes[3] ^= b'O';
        [bytes[2], bytes[3], bytes[0], bytes[1]]
    }

    fn make_commkey(key: i32, session_id: u16) -> [u8; 4] {
        const TICKS: u8 = 50; // 0x32 theo chuẩn ZKTeco (pyzk)
        let s = Self::build_commkey_base(key, session_id);
        [s[0] ^ TICKS, s[1] ^ TICKS, TICKS, s[3] ^ TICKS]
    }

    fn make_commkey_alt(key: i32, session_id: u16) -> [u8; 4] {
        const TICKS: u8 = 50;
        let s = Self::build_commkey_base(key, session_id);
        [s[0] ^ TICKS, s[1] ^ TICKS, s[2] ^ TICKS, s[3] ^ TICKS]
    }

    fn decode_zk_time(val: u32) -> Option<String> {
        let sec = val % 60;
        let mut v = val / 60;
        let min = v % 60;
        v /= 60;
        let hour = v % 24;
        v /= 24;
        let day = (v % 31) + 1;
        v /= 31;
        let month = (v % 12) + 1;
        let year = (v / 12) + 2000;

        let d = NaiveDate::from_ymd_opt(year as i32, month, day)?;
        let t = NaiveTime::from_hms_opt(hour, min, sec)?;
        Some(NaiveDateTime::new(d, t).format("%Y-%m-%d %H:%M:%S").to_string())
    }

    fn encode_zk_time(dt: NaiveDateTime) -> u32 {
        use chrono::{Datelike, Timelike};
        let year = (dt.year() - 2000).max(0) as u32;
        let month = dt.month() - 1;
        let day = dt.day() - 1;
        ((year * 12 * 31 + month * 31 + day) * 86400)
            + dt.hour() * 3600
            + dt.minute() * 60
            + dt.second()
    }

    async fn read_buffer_with_cmd(&mut self, cmd_id: u16, req: &[u8]) -> Result<Vec<u8>> {
        let (cmd, _, payload) = self.send_command(cmd_id, req).await?;

        if cmd == CMD_ACK_OK || cmd == CMD_ACK_DATA {
            return Ok(payload);
        }
        if cmd != CMD_PREPARE_DATA {
            if cmd == CMD_ACK_ERROR {
                return Ok(Vec::new());
            }
            bail!("Máy chấm công trả về mã lỗi không mong đợi: {}", cmd);
        }

        if payload.len() < 4 {
            return Ok(Vec::new());
        }
        let total_size = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
        let mut data = Vec::with_capacity(total_size);

        while data.len() < total_size {
            let stream = self
                .stream
                .as_mut()
                .ok_or_else(|| anyhow!("Mất kết nối tới máy chấm công"))?;
            let (pkt_cmd, _, pkt_payload) = Self::read_tcp_packet(stream).await?;
            if pkt_cmd == CMD_DATA || pkt_cmd == CMD_ACK_DATA {
                data.extend_from_slice(&pkt_payload);
            } else {
                break;
            }
        }

        let _ = self.send_command(CMD_FREE_DATA, &[]).await;
        if data.len() > total_size {
            data.truncate(total_size);
        }
        Ok(data)
    }

    async fn read_with_buffer(&mut self, fct: u8) -> Result<Vec<u8>> {
        // Thử CMD_DB_RRQ (7) trước cho các dòng máy ZKTeco/Ronald Jack chuẩn cũ/phổ biến
        match self.read_buffer_with_cmd(CMD_DB_RRQ, &[fct]).await {
            Ok(data) if !data.is_empty() => return Ok(data),
            Err(_) => {
                // Nếu lệnh này làm rớt/lệch TCP thì kết nối lại trước khi fallback
                self.stream = None;
                let _ = self.connect().await;
            }
            _ => {}
        }
        // Fallback sang CMD_DATA_WRRQ (1503) cho firmware mới hơn
        let mut req = [0u8; 11];
        req[0] = 1;
        req[1] = fct;
        self.read_buffer_with_cmd(CMD_DATA_WRRQ, &req).await
    }

    fn trim_zk_str(slice: &[u8]) -> String {
        let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
        String::from_utf8_lossy(&slice[..end]).trim().to_string()
    }

    fn write_zk_str(dst: &mut [u8], s: &str) {
        let bytes = s.as_bytes();
        let n = bytes.len().min(dst.len().saturating_sub(1));
        dst[..n].copy_from_slice(&bytes[..n]);
    }

    fn parse_fingerprints(raw: &[u8]) -> HashMap<u16, Vec<DeviceFingerprint>> {
        let mut map: HashMap<u16, Vec<DeviceFingerprint>> = HashMap::new();
        if raw.len() < 6 {
            return map;
        }
        let start_offset = if raw.len() > 4 {
            let declared = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
            if declared == raw.len() - 4 {
                4
            } else {
                let sz0 = u16::from_le_bytes([raw[0], raw[1]]) as usize;
                if sz0 >= 6 && sz0 <= raw.len() { 0 } else { 4 }
            }
        } else {
            0
        };
        let mut pos = start_offset;
        while pos + 6 <= raw.len() {
            let size = u16::from_le_bytes([raw[pos], raw[pos + 1]]) as usize;
            if size < 6 || pos + size > raw.len() {
                break;
            }
            let uid = u16::from_le_bytes([raw[pos + 2], raw[pos + 3]]);
            let finger_index = raw[pos + 4];
            let valid = raw[pos + 5];
            let template_data = raw[pos + 6..pos + size].to_vec();
            if finger_index <= 9 && !template_data.is_empty() {
                map.entry(uid).or_default().push(DeviceFingerprint {
                    finger_index,
                    template_data,
                    valid,
                });
            }
            pos += size;
        }
        map
    }

    async fn read_option_str(&mut self, key: &str) -> Option<String> {
        let mut req = key.as_bytes().to_vec();
        req.push(0);
        match self.send_command(CMD_OPTIONS_RRQ, &req).await {
            Ok((cmd, _, payload)) => {
                if (cmd == CMD_ACK_OK || cmd == CMD_ACK_DATA) && !payload.is_empty() {
                    let s = Self::trim_zk_str(&payload);
                    if let Some((_, val)) = s.split_once('=') {
                        let v = val.trim();
                        if !v.is_empty() {
                            return Some(v.to_string());
                        }
                    } else if !s.is_empty() {
                        return Some(s);
                    }
                }
            }
            Err(_) => {
                // Khôi phục kết nối nếu máy chấm công ngắt khi không hỗ trợ option key
                self.stream = None;
                let _ = self.connect().await;
            }
        }
        None
    }

    async fn read_option_bool(&mut self, keys: &[&str]) -> Option<bool> {
        for key in keys {
            if let Some(val) = self.read_option_str(key).await {
                let v = val.trim().to_ascii_lowercase();
                if v == "0" || v == "false" || v == "disable" || v == "no" {
                    return Some(false);
                }
                if !v.is_empty() {
                    return Some(true);
                }
            }
        }
        None
    }

    async fn read_option_u32(&mut self, keys: &[&str]) -> Option<u32> {
        for key in keys {
            if let Some(val) = self.read_option_str(key).await {
                if let Ok(n) = val.trim().parse::<u32>() {
                    return Some(n);
                }
            }
        }
        None
    }

    async fn read_raw_users(&mut self) -> Result<Vec<(u16, DeviceEmployee)>> {
        let raw = self.read_with_buffer(FCT_USER).await?;
        let mut out = Vec::new();
        if raw.is_empty() {
            return Ok(out);
        }
        let body = if raw.len() > 4 {
            let declared = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
            if declared > 0 && declared <= raw.len() - 4 && (declared % 72 == 0 || declared % 28 == 0) {
                &raw[4..4 + declared]
            } else if (raw.len() - 4) % 72 == 0 || (raw.len() - 4) % 28 == 0 {
                &raw[4..]
            } else if raw.len() % 72 == 0 || raw.len() % 28 == 0 {
                &raw[..]
            } else {
                &raw[4..]
            }
        } else {
            &raw[..]
        };

        if body.len() >= 72 && (body.len() % 72 == 0 || body.len() % 28 != 0) {
            for rec in body.chunks_exact(72) {
                let uid = u16::from_le_bytes([rec[0], rec[1]]);
                let privilege = rec[2];
                let password = Self::trim_zk_str(&rec[3..11]);
                let full_name = Self::trim_zk_str(&rec[11..35]);
                let card_val = u32::from_le_bytes([rec[35], rec[36], rec[37], rec[38]]);
                let card_number = if card_val > 0 { card_val.to_string() } else { String::new() };
                let mut emp_code = Self::trim_zk_str(&rec[48..57]);
                if emp_code.is_empty() && uid > 0 {
                    emp_code = uid.to_string();
                }
                if !emp_code.is_empty() {
                    out.push((
                        uid,
                        DeviceEmployee {
                            emp_code: emp_code.clone(),
                            full_name: if full_name.is_empty() { emp_code } else { full_name },
                            privilege,
                            card_number,
                            password,
                            fingerprints: Vec::new(),
                            photo_base64: String::new(),
                        },
                    ));
                }
            }
        } else if body.len() >= 28 {
            for rec in body.chunks_exact(28) {
                let uid = u16::from_le_bytes([rec[0], rec[1]]);
                let privilege = rec[2];
                let password = Self::trim_zk_str(&rec[3..8]);
                let full_name = Self::trim_zk_str(&rec[8..16]);
                let card_val = u32::from_le_bytes([rec[16], rec[17], rec[18], rec[19]]);
                let card_number = if card_val > 0 { card_val.to_string() } else { String::new() };
                let user_id = u32::from_le_bytes([rec[24], rec[25], rec[26], rec[27]]);
                let emp_code = if user_id > 0 { user_id.to_string() } else { uid.to_string() };
                out.push((
                    uid,
                    DeviceEmployee {
                        emp_code: emp_code.clone(),
                        full_name: if full_name.is_empty() { emp_code } else { full_name },
                        privilege,
                        card_number,
                        password,
                        fingerprints: Vec::new(),
                        photo_base64: String::new(),
                    },
                ));
            }
        }
        Ok(out)
    }

    async fn ensure_alive(&mut self) -> Result<()> {
        if self.stream.is_some() {
            match self.send_command(CMD_GET_TIME, &[]).await {
                Ok((cmd, _, _)) if cmd == CMD_ACK_OK || cmd == CMD_ACK_DATA => return Ok(()),
                _ => {
                    self.stream = None;
                    self.session_id = 0;
                }
            }
        }
        self.connect().await
    }
}

#[async_trait]
impl AttendanceDeviceDriver for ZktecoDriver {
    async fn connect(&mut self) -> Result<()> {
        if self.stream.is_some() {
            return Ok(());
        }

        let port = if self.cfg.port == 0 { 4370 } else { self.cfg.port };
        let target = format!("{}:{}", self.cfg.host.trim(), port);
        let mut addrs = timeout(IO_TIMEOUT, lookup_host(&target))
            .await
            .with_context(|| format!("Timeout phân giải địa chỉ {}", target))?
            .with_context(|| format!("Không phân giải được địa chỉ {}", target))?;

        let addr = addrs
            .next()
            .ok_or_else(|| anyhow!("Không tìm thấy IP cho địa chỉ {}", target))?;

        let stream = timeout(IO_TIMEOUT, TcpStream::connect(addr))
            .await
            .with_context(|| format!("Timeout kết nối TCP tới {}", target))?
            .with_context(|| format!("Không thể kết nối TCP tới {}", target))?;

        self.stream = Some(stream);
        self.session_id = 0;
        self.reply_id = 0;

        let (cmd, session_id, _) = self.send_command(CMD_CONNECT, &[]).await?;
        self.session_id = session_id;

        if cmd == CMD_ACK_UNAUTH {
            let mut authed = false;
            for payload in [
                Self::make_commkey(self.cfg.comm_key, self.session_id),
                Self::make_commkey_alt(self.cfg.comm_key, self.session_id),
            ] {
                if let Ok((auth_cmd, _, _)) = self.send_command(CMD_AUTH, &payload).await {
                    if auth_cmd == CMD_ACK_OK {
                        authed = true;
                        break;
                    }
                }
            }

            // Nếu CommKey = 0 (mặc định) và máy không bắt buộc xác thực khi đọc trực tiếp
            if !authed && self.cfg.comm_key == 0 {
                if let Ok((ver_cmd, _, _)) = self.send_command(CMD_VERSION, &[]).await {
                    if ver_cmd == CMD_ACK_OK || ver_cmd == CMD_ACK_DATA {
                        authed = true;
                    }
                }
            }

            if !authed {
                self.stream = None;
                bail!("Sai mã bảo mật (CommKey) của máy chấm công");
            }
        } else if cmd != CMD_ACK_OK {
            self.stream = None;
            bail!("Máy chấm công từ chối kết nối (cmd={})", cmd);
        }

        Ok(())
    }

    async fn disconnect(&mut self) -> Result<()> {
        if self.stream.is_some() {
            let _ = self.send_command(CMD_EXIT, &[]).await;
            self.stream = None;
            self.session_id = 0;
        }
        Ok(())
    }

    fn is_connected(&self) -> bool {
        self.stream.is_some()
    }

    async fn test_connection(&mut self) -> Result<DeviceInfo> {
        self.connect().await?;
        let (cmd, _, payload) = self.send_command(CMD_GET_TIME, &[]).await?;
        let device_time = if (cmd == CMD_ACK_OK || cmd == CMD_ACK_DATA) && payload.len() >= 4 {
            let raw = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
            Self::decode_zk_time(raw)
        } else {
            None
        };
        Ok(DeviceInfo {
            online: true,
            device_time,
            message: format!("Kết nối ZKTeco thành công tới {}:{}", self.cfg.host, self.cfg.port),
            ..Default::default()
        })
    }

    async fn get_device_info(&mut self) -> Result<DeviceInfo> {
        let mut info = self.test_connection().await?;

        // 1. Đọc số lượng User / Vân tay / Log trước khi gửi các lệnh OPTIONS_RRQ
        if let Ok((cmd, _, payload)) = self.send_command(CMD_GET_FREE_SIZES, &[]).await {
            if (cmd == CMD_ACK_OK || cmd == CMD_ACK_DATA) && payload.len() >= 20 {
                let read_u32 = |idx: usize| -> Option<u32> {
                    let off = idx * 4;
                    if off + 4 <= payload.len() {
                        Some(u32::from_le_bytes([
                            payload[off],
                            payload[off + 1],
                            payload[off + 2],
                            payload[off + 3],
                        ]))
                    } else {
                        None
                    }
                };
                info.user_count = read_u32(4);
                info.fp_count = read_u32(6);
                info.log_count = read_u32(8);
                if let Some(uc) = read_u32(15) {
                    if uc > 0 { info.user_capacity = Some(uc); }
                }
                if let Some(fc) = read_u32(16) {
                    if fc > 0 { info.fp_capacity = Some(fc); }
                }
                if let Some(lc) = read_u32(17) {
                    if lc > 0 { info.log_capacity = Some(lc); }
                }
            }
        }

        // 2. Đọc Firmware version
        if let Ok((cmd, _, payload)) = self.send_command(CMD_VERSION, &[]).await {
            if (cmd == CMD_ACK_OK || cmd == CMD_ACK_DATA) && !payload.is_empty() {
                let fw = Self::trim_zk_str(&payload);
                if !fw.is_empty() {
                    info.firmware_version = Some(fw);
                }
            }
        }

        // 3. Đọc các thông số thiết bị chuẩn (tự reconnect nếu một key không hỗ trợ làm rớt TCP)
        info.serial_number = self.read_option_str("~SerialNumber").await;
        info.device_name = self.read_option_str("~DeviceName").await;
        info.platform = self.read_option_str("~Platform").await;
        info.produce_date = self.read_option_str("~ProductTime").await;
        info.ip_address = self.read_option_str("IPAddress").await;
        info.mac_address = self.read_option_str("MAC").await;
        info.oem_vendor = self.read_option_str("~OEMVendor").await;
        info.zkfp_version = self.read_option_str("~ZKFPVersion").await;

        info.lock_enabled = self.read_option_bool(&["LockFunOn"]).await;
        info.rf_card_enabled = self.read_option_bool(&["~RFCardOn", "IsSupportRFCard"]).await;
        info.sms_enabled = self.read_option_bool(&["~SMSOn", "SMSFunOn"]).await;
        info.usb_disk_enabled = self.read_option_bool(&["~UDiskFunOn", "IsSupportUDisk"]).await;
        info.usb_client_enabled = self.read_option_bool(&["~UClientFunOn"]).await;
        info.remote_id_enabled = self.read_option_bool(&["~RIServerOn", "ADMS"]).await;
        info.face_enabled = self.read_option_bool(&["FaceFunOn"]).await;

        let only_rf = self.read_option_bool(&["~IsOnlyRFMachine"]).await.unwrap_or(false);
        let plat_upper = info.platform.as_deref().unwrap_or("").to_ascii_uppercase();
        let screen = if plat_upper.contains("TFT") || self.read_option_bool(&["~TFT"]).await.unwrap_or(false) {
            "Màn hình màu TFT"
        } else if !plat_upper.is_empty() {
            "Màn hình chuẩn"
        } else {
            "Không rõ"
        };
        let auth_mode = if info.face_enabled.unwrap_or(false) {
            "Khuôn mặt + Vân tay + Thẻ"
        } else if only_rf {
            "Chỉ thẻ từ (RF)"
        } else if info.rf_card_enabled.unwrap_or(false) {
            "Vân tay + Thẻ từ"
        } else {
            "Vân tay"
        };
        info.device_type = Some(format!("{} • {}", auth_mode, screen));

        if info.user_capacity.is_none() {
            if let Some(v) = self.read_option_u32(&["~MaxUserCount"]).await {
                if v > 0 { info.user_capacity = Some(if v < 1000 { v * 100 } else { v }); }
            }
        }
        if info.fp_capacity.is_none() {
            if let Some(v) = self.read_option_u32(&["~MaxFingerCount"]).await {
                if v > 0 { info.fp_capacity = Some(if v < 1000 { v * 100 } else { v }); }
            }
        }
        if info.log_capacity.is_none() {
            if let Some(v) = self.read_option_u32(&["~MaxAttLogCount"]).await {
                if v > 0 { info.log_capacity = Some(if v < 1000 { v * 10000 } else { v }); }
            }
        }
        Ok(info)
    }

    async fn fetch_employees(&mut self) -> Result<Vec<DeviceEmployee>> {
        let was_connected = self.stream.is_some();
        self.connect().await?;
        let _ = self.send_command(CMD_DISABLEDEVICE, &[]).await;
        let mut users_res = self.read_raw_users().await;
        let mut fp_raw = self.read_with_buffer(FCT_FINGERTMP).await.unwrap_or_default();
        let _ = self.send_command(CMD_ENABLEDEVICE, &[]).await;

        let need_retry = was_connected
            && match &users_res {
                Err(_) => true,
                Ok(list) => list.is_empty(),
            };
        if need_retry {
            let _ = self.disconnect().await;
            self.connect().await?;
            let _ = self.send_command(CMD_DISABLEDEVICE, &[]).await;
            users_res = self.read_raw_users().await;
            fp_raw = self.read_with_buffer(FCT_FINGERTMP).await.unwrap_or_default();
            let _ = self.send_command(CMD_ENABLEDEVICE, &[]).await;
        }

        let mut users = users_res?;
        let mut fp_map = Self::parse_fingerprints(&fp_raw);

        let mut result = Vec::with_capacity(users.len());
        for (uid, mut emp) in users.drain(..) {
            if let Some(fps) = fp_map.remove(&uid) {
                emp.fingerprints = fps;
            }
            result.push(emp);
        }
        Ok(result)
    }

    async fn push_employees(&mut self, employees: &[DeviceEmployee]) -> Result<usize> {
        self.push_employees_with_options(employees, &PushSyncOptions::default())
            .await
    }

    async fn push_employees_with_options(
        &mut self,
        employees: &[DeviceEmployee],
        options: &PushSyncOptions,
    ) -> Result<usize> {
        self.ensure_alive().await?;
        let _ = self.send_command(CMD_DISABLEDEVICE, &[]).await;

        let existing = self.read_raw_users().await.unwrap_or_default();
        let mut code_to_user: HashMap<String, (u16, DeviceEmployee)> = HashMap::new();
        let mut max_uid: u16 = 0;
        for (uid, emp) in existing {
            max_uid = max_uid.max(uid);
            code_to_user.insert(emp.emp_code.clone(), (uid, emp));
        }

        let mut pushed = 0usize;
        for emp in employees {
            let (uid, old_opt) = if let Some((u, old)) = code_to_user.get(&emp.emp_code) {
                (*u, Some(old))
            } else {
                max_uid = max_uid.saturating_add(1).max(1);
                (max_uid, None)
            };

            let final_name = if options.sync_name {
                emp.full_name.as_str()
            } else {
                old_opt.map(|o| o.full_name.as_str()).unwrap_or("")
            };
            let final_priv = if options.sync_privilege {
                emp.privilege
            } else {
                old_opt.map(|o| o.privilege).unwrap_or(0)
            };
            let final_pass = if options.sync_password {
                emp.password.as_str()
            } else {
                old_opt.map(|o| o.password.as_str()).unwrap_or("")
            };
            let final_card = if options.sync_card {
                emp.card_number.as_str()
            } else {
                old_opt.map(|o| o.card_number.as_str()).unwrap_or("")
            };

            let mut pkt = [0u8; 72];
            pkt[0..2].copy_from_slice(&uid.to_le_bytes());
            pkt[2] = final_priv;
            Self::write_zk_str(&mut pkt[3..11], final_pass);
            Self::write_zk_str(&mut pkt[11..35], final_name);
            let card_u32 = final_card.trim().parse::<u32>().unwrap_or(0);
            pkt[35..39].copy_from_slice(&card_u32.to_le_bytes());
            pkt[39] = 1; // group = 1
            Self::write_zk_str(&mut pkt[48..57], &emp.emp_code);

            let (cmd, _, _) = self.send_command(CMD_USER_WRQ, &pkt).await?;
            if cmd == CMD_ACK_OK {
                pushed += 1;
                if options.sync_fingerprints {
                    for fp in &emp.fingerprints {
                        let mut fp_pkt = Vec::with_capacity(6 + fp.template_data.len());
                        let total_len = (6 + fp.template_data.len()) as u16;
                        fp_pkt.extend_from_slice(&total_len.to_le_bytes());
                        fp_pkt.extend_from_slice(&uid.to_le_bytes());
                        fp_pkt.push(fp.finger_index);
                        fp_pkt.push(fp.valid);
                        fp_pkt.extend_from_slice(&fp.template_data);
                        let _ = self.send_command(CMD_USERTEMP_WRQ, &fp_pkt).await;
                    }
                }
            }
        }

        let _ = self.send_command(CMD_REFRESHDATA, &[]).await;
        let _ = self.send_command(CMD_ENABLEDEVICE, &[]).await;
        Ok(pushed)
    }

    async fn delete_user(&mut self, emp_code: &str) -> Result<()> {
        self.ensure_alive().await?;
        let _ = self.send_command(CMD_DISABLEDEVICE, &[]).await;
        let existing = self.read_raw_users().await.unwrap_or_default();
        let uid = existing
            .into_iter()
            .find(|(_, e)| e.emp_code == emp_code.trim())
            .map(|(u, _)| u)
            .ok_or_else(|| anyhow!("Không tìm thấy nhân viên {} trên máy chấm công", emp_code))?;

        let uid_le = uid.to_le_bytes();
        // 1. Thử xóa trực tiếp bằng UID 2-byte
        let (mut cmd, _, _) = self.send_command(CMD_DELETE_USER, &uid_le).await?;

        // 2. Nếu lỗi (vd cmd=2001), xóa mẫu vân tay của UID trước rồi thử xóa lại
        if cmd != CMD_ACK_OK {
            for finger_idx in 0..=9u8 {
                let _ = self
                    .send_command(CMD_DELETE_USERTEMP, &[uid_le[0], uid_le[1], finger_idx])
                    .await;
            }
            let _ = self.send_command(CMD_DELETE_USERTEMP, &uid_le).await;
            if let Ok((c, _, _)) = self.send_command(CMD_DELETE_USER, &uid_le).await {
                cmd = c;
            }
        }

        // 3. Fallback: payload 4-byte [uid_lo, uid_hi, 0, 0]
        if cmd != CMD_ACK_OK {
            if let Ok((c, _, _)) = self
                .send_command(CMD_DELETE_USER, &[uid_le[0], uid_le[1], 0, 0])
                .await
            {
                cmd = c;
            }
        }

        // 4. Fallback: payload 24-byte emp_code (chuẩn một số firmware mới)
        if cmd != CMD_ACK_OK {
            let mut code_buf = [0u8; 24];
            Self::write_zk_str(&mut code_buf, emp_code.trim());
            if let Ok((c, _, _)) = self.send_command(CMD_DELETE_USER, &code_buf).await {
                cmd = c;
            }
        }

        // 5. Fallback: một số máy yêu cầu bật thiết bị trước khi nhận CMD_DELETE_USER
        if cmd != CMD_ACK_OK {
            let _ = self.send_command(CMD_ENABLEDEVICE, &[]).await;
            if let Ok((c, _, _)) = self.send_command(CMD_DELETE_USER, &uid_le).await {
                cmd = c;
            }
        }

        let _ = self.send_command(CMD_REFRESHDATA, &[]).await;
        let _ = self.send_command(CMD_ENABLEDEVICE, &[]).await;
        if cmd != CMD_ACK_OK {
            bail!("Xóa nhân viên trên máy thất bại (cmd={})", cmd);
        }
        Ok(())
    }

    async fn fetch_logs(&mut self) -> Result<Vec<DeviceLog>> {
        let was_connected = self.stream.is_some();
        self.connect().await?;
        let _ = self.send_command(CMD_DISABLEDEVICE, &[]).await;
        let mut raw_res = self.read_with_buffer(FCT_ATTLOG).await;
        let _ = self.send_command(CMD_ENABLEDEVICE, &[]).await;

        let need_retry = was_connected
            && match &raw_res {
                Err(_) => true,
                Ok(buf) => buf.len() < 4,
            };
        if need_retry {
            let _ = self.disconnect().await;
            self.connect().await?;
            let _ = self.send_command(CMD_DISABLEDEVICE, &[]).await;
            raw_res = self.read_with_buffer(FCT_ATTLOG).await;
            let _ = self.send_command(CMD_ENABLEDEVICE, &[]).await;
        }
        let raw = raw_res?;

        if raw.len() < 4 {
            return Ok(Vec::new());
        }
        let body = if raw.len() > 4 {
            let declared = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
            if declared > 0 && declared <= raw.len() - 4 && (declared % 40 == 0 || declared % 16 == 0) {
                &raw[4..4 + declared]
            } else if (raw.len() - 4) % 40 == 0 || (raw.len() - 4) % 16 == 0 {
                &raw[4..]
            } else {
                &raw[..]
            }
        } else {
            &raw[..]
        };

        let mut logs = Vec::new();
        if body.len() % 40 == 0 {
            for rec in body.chunks_exact(40) {
                let emp_code = Self::trim_zk_str(&rec[2..11]);
                let status_byte = rec[26];
                let raw_time = u32::from_le_bytes([rec[27], rec[28], rec[29], rec[30]]);
                if !emp_code.is_empty() {
                    if let Some(punch_time) = Self::decode_zk_time(raw_time) {
                        logs.push(DeviceLog {
                            emp_code,
                            punch_time,
                            verify_mode: format!("Mode {}", status_byte),
                        });
                    }
                }
            }
        } else if body.len() % 16 == 0 {
            for rec in body.chunks_exact(16) {
                let uid = u32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]);
                let raw_time = u32::from_le_bytes([rec[4], rec[5], rec[6], rec[7]]);
                if let Some(punch_time) = Self::decode_zk_time(raw_time) {
                    logs.push(DeviceLog {
                        emp_code: uid.to_string(),
                        punch_time,
                        verify_mode: format!("Mode {}", rec[8]),
                    });
                }
            }
        }
        Ok(logs)
    }

    async fn sync_time(&mut self) -> Result<String> {
        self.sync_time_at(None).await
    }

    async fn sync_time_at(&mut self, custom_time: Option<NaiveDateTime>) -> Result<String> {
        self.ensure_alive().await?;
        let target = custom_time.unwrap_or_else(|| Local::now().naive_local());
        let encoded = Self::encode_zk_time(target);
        let (cmd, _, _) = self
            .send_command(CMD_SET_TIME, &encoded.to_le_bytes())
            .await?;
        if cmd != CMD_ACK_OK && cmd != CMD_ACK_DATA {
            bail!("Đồng bộ giờ thất bại (cmd={})", cmd);
        }
        Ok(target.format("%Y-%m-%d %H:%M:%S").to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_make_commkey_ticks_50() {
        // Với key = 0, session_id = 0:
        // bytes = [0 ^ 'Z', 0 ^ 'K', 0 ^ 'S', 0 ^ 'O'] = [0x5A, 0x4B, 0x53, 0x4F]
        // swapped = [0x53, 0x4F, 0x5A, 0x4B]
        // XOR ticks=50 (0x32): [0x53^0x32, 0x4F^0x32, 0x32, 0x4B^0x32] = [0x61, 0x7D, 0x32, 0x79]
        let out = ZktecoDriver::make_commkey(0, 0);
        assert_eq!(out, [0x61, 0x7D, 0x32, 0x79]);

        let alt = ZktecoDriver::make_commkey_alt(0, 0);
        assert_eq!(alt, [0x61, 0x7D, 0x5A ^ 0x32, 0x79]);
    }
}
