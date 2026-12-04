#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use phan_mem_cham_cong::app_config::{AppConfig, APP_VERSION};
use phan_mem_cham_cong::db::init_db;
use phan_mem_cham_cong::gui::run_gui;
use phan_mem_cham_cong::routes::devices::connect_all_active_devices;
use phan_mem_cham_cong::scheduler::spawn_auto_sync_scheduler;
use phan_mem_cham_cong::server::build_app;
use phan_mem_cham_cong::state::AppState;
use std::net::SocketAddr;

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

        let app = build_app(state.clone());
        let port = cfg.server_port;
        rt.spawn(async move {
            let addr = SocketAddr::from(([0, 0, 0, 0], port));
            tracing::info!("Phần mềm Chấm công v{} đang chạy tại http://localhost:{}", APP_VERSION, port);
            let listener = tokio::net::TcpListener::bind(addr)
                .await
                .expect("Không thể mở cổng Web Server");
            axum::serve(listener, app)
                .await
                .expect("Lỗi chạy Web Server");
        });
    }

    // Chạy Desktop GUI chuẩn Windows 7 trên luồng chính
    run_gui(rt.handle().clone(), state, cfg);
    Ok(())
}
