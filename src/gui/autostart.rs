#[cfg(windows)]
mod win_impl {
    use anyhow::{bail, Result};
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
    };

    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const VALUE_NAME: &str = "TimeCoreAttendance";
    const LEGACY_VALUE_NAME: &str = "PhanMemChamCong";

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn is_auto_start_enabled() -> bool {
        unsafe {
            let mut hkey: HKEY = null_mut();
            let subkey = to_wide(RUN_SUBKEY);
            let status = RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey);
            if status != ERROR_SUCCESS {
                return false;
            }
            let val_name = to_wide(VALUE_NAME);
            let mut size: u32 = 0;
            let q = RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                null_mut(),
                null_mut(),
                null_mut(),
                &mut size,
            );
            RegCloseKey(hkey);
            q == ERROR_SUCCESS
        }
    }

    pub fn set_auto_start(enable: bool) -> Result<()> {
        unsafe {
            let mut hkey: HKEY = null_mut();
            let subkey = to_wide(RUN_SUBKEY);
            let status = RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_WRITE, &mut hkey);
            if status != ERROR_SUCCESS {
                bail!("Không thể mở Windows Registry Run key (mã lỗi {})", status);
            }
            let val_name = to_wide(VALUE_NAME);
            let legacy_name = to_wide(LEGACY_VALUE_NAME);
            let _ = RegDeleteValueW(hkey, legacy_name.as_ptr());

            let res = if enable {
                let exe = std::env::current_exe()?;
                let cmd = format!("\"{}\"", exe.display());
                let wide_cmd = to_wide(&cmd);
                let byte_len = (wide_cmd.len() * 2) as u32;
                RegSetValueExW(
                    hkey,
                    val_name.as_ptr(),
                    0,
                    REG_SZ,
                    wide_cmd.as_ptr() as *const u8,
                    byte_len,
                )
            } else {
                RegDeleteValueW(hkey, val_name.as_ptr())
            };
            RegCloseKey(hkey);
            if res != ERROR_SUCCESS && enable {
                bail!("Không thể ghi giá trị Auto Start vào Registry (mã lỗi {})", res);
            }
            Ok(())
        }
    }
}

#[cfg(not(windows))]
mod win_impl {
    use anyhow::Result;
    pub fn is_auto_start_enabled() -> bool {
        false
    }
    pub fn set_auto_start(_enable: bool) -> Result<()> {
        Ok(())
    }
}

pub use win_impl::{is_auto_start_enabled, set_auto_start};
