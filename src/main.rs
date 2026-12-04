#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use timecore_attendance::app_config::AppConfig;
use timecore_attendance::db::init_db;
use timecore_attendance::gui::run_gui;
use timecore_attendance::routes::devices::connect_all_active_devices;
use timecore_attendance::scheduler::spawn_auto_sync_scheduler;
use timecore_attendance::state::AppState;

#[cfg(windows)]
mod single_instance {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, MessageBoxW, SetForegroundWindow, ShowWindow, MB_ICONERROR, MB_OK, SW_RESTORE,
        SW_SHOW,
    };

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(
            lp_mutex_attributes: *const core::ffi::c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> HANDLE;
    }

    pub struct SingleInstanceGuard(HANDLE);

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn acquire_or_exit() -> SingleInstanceGuard {
        unsafe {
            let mutex_name = to_wide("Local\\TimeCoreAttendanceSingleInstance");
            let handle = CreateMutexW(null(), 0, mutex_name.as_ptr());
            let err = GetLastError();
            if !handle.is_null() && err == ERROR_ALREADY_EXISTS {
                let class_name = to_wide("TimeCoreAttendanceGui");
                let existing = FindWindowW(class_name.as_ptr(), null());
                if !existing.is_null() {
                    ShowWindow(existing, SW_RESTORE);
                    ShowWindow(existing, SW_SHOW);
                    SetForegroundWindow(existing);
                }

                let title = to_wide("TimeCore Attendance - Lỗi khởi động");
                let msg = to_wide(
                    "Ứng dụng TimeCore Attendance đang chạy!\nVui lòng kiểm tra trên thanh tác vụ hoặc khay hệ thống (System Tray).",
                );
                MessageBoxW(null_mut(), msg.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);

                CloseHandle(handle);
                std::process::exit(1);
            }
            SingleInstanceGuard(handle)
        }
    }
}

fn main() -> anyhow::Result<()> {
    #[cfg(windows)]
    let _instance_guard = single_instance::acquire_or_exit();

    tracing_subscriber::fmt::init();

    let cfg_path = AppConfig::config_file_path();
    let cfg = AppConfig::load_or_create(&cfg_path)?;

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    let pool = rt.block_on(init_db(&cfg.db_path))?;
    let state = AppState::new(pool, cfg.jwt_secret.clone());

    // Khởi chạy các tác vụ nền trong Tokio runtime
    {
        let _guard = rt.enter();
        state
            .device_manager
            .clone()
            .spawn_idle_reaper(state.pool.clone());
        spawn_auto_sync_scheduler(state.pool.clone(), state.device_manager.clone());

        // Tự động kết nối tất cả máy chấm công đang bật ngay khi mới mở app
        let startup_pool = state.pool.clone();
        let startup_mgr = state.device_manager.clone();
        rt.spawn(async move {
            let p = startup_pool.read().await.clone();
            connect_all_active_devices(&p, &startup_mgr).await;
        });
    }

    // Chạy Desktop GUI Windows trên luồng chính (tự động Start Web Server khi mở app)
    run_gui(rt.handle().clone(), state, cfg);
    Ok(())
}
