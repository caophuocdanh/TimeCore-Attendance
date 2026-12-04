#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use timecore_attendance::app_config::AppConfig;
use timecore_attendance::db::init_db;
use timecore_attendance::gui::run_gui;
use timecore_attendance::routes::devices::connect_all_active_devices;
use timecore_attendance::scheduler::spawn_auto_sync_scheduler;
use timecore_attendance::state::AppState;

fn main() -> anyhow::Result<()> {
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
