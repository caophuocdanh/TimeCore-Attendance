pub mod autostart;

#[cfg(windows)]
mod win_gui {
    use super::autostart::{is_auto_start_enabled, set_auto_start};
    use crate::app_config::{AppConfig, APP_VERSION};
    use crate::db::{init_db, update_admin_password};
    use crate::server::build_app;
    use crate::state::AppState;
    use std::cell::RefCell;
    use std::net::SocketAddr;
    use std::ptr::{null, null_mut};
    use std::time::Duration;
    use tokio::runtime::Handle;
    use tokio::sync::oneshot;
    use tokio::task::JoinHandle;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateFontW, DeleteObject, GetStockObject, GetSysColorBrush, InvalidateRect, SetBkMode,
        SetTextColor, COLOR_BTNFACE, DEFAULT_CHARSET, DEFAULT_GUI_FONT, HDC, HFONT, TRANSPARENT,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    use windows_sys::Win32::UI::Controls::{
        InitCommonControlsEx, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
        NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        DispatchMessageW, GetCursorPos, GetDlgItem, GetMessageW, GetWindowTextLengthW,
        GetWindowTextW, LoadCursorW, LoadIconW, LoadImageW, MessageBoxW, PostQuitMessage,
        RegisterClassW, SendMessageW, SetForegroundWindow, SetWindowTextW, ShowWindow,
        TrackPopupMenu, TranslateMessage, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_GROUPBOX,
        BS_PUSHBUTTON, CW_USEDEFAULT, ES_AUTOHSCROLL, ES_NUMBER, ES_PASSWORD, HICON, ICON_BIG,
        ICON_SMALL, IDC_ARROW, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTCOLOR, LR_SHARED, MB_ICONERROR,
        MB_ICONINFORMATION, MB_OK, MF_SEPARATOR, MF_STRING, MSG, SC_MINIMIZE,
        SW_HIDE, SW_RESTORE, SW_SHOW, TPM_BOTTOMALIGN, TPM_LEFTALIGN, WM_APP, WM_CLOSE,
        WM_COMMAND, WM_CREATE, WM_CTLCOLORSTATIC, WM_DESTROY, WM_LBUTTONDBLCLK, WM_RBUTTONUP,
        WM_SETFONT, WM_SETICON, WM_SYSCOMMAND, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD,
        WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
    };

    const ID_EDIT_DB_PATH: i32 = 101;
    const ID_BTN_BROWSE_DB: i32 = 102;
    const ID_BTN_CONNECT_DB: i32 = 103;
    const ID_EDIT_PORT: i32 = 104;
    const ID_BTN_SAVE_PORT: i32 = 105;
    const ID_EDIT_ADMIN_PASS: i32 = 201;
    const ID_BTN_CHANGE_PASS: i32 = 203;
    const ID_CHK_AUTOSTART: i32 = 301;
    const ID_CHK_MINIMIZE_CLOSE: i32 = 302;
    const ID_LBL_STATUS: i32 = 400;
    const ID_BTN_OPEN_WEB: i32 = 401;
    const ID_BTN_TO_TRAY: i32 = 402;
    const ID_BTN_EXIT: i32 = 403;
    const ID_BTN_START_STOP: i32 = 404;

    const ID_TRAY_SHOW: usize = 501;
    const ID_TRAY_WEB: usize = 502;
    const ID_TRAY_EXIT: usize = 503;

    const WM_TRAYICON: u32 = WM_APP + 1;
    const TRAY_UID: u32 = 1;

    // COLORREF format: 0x00BBGGRR
    const COLOR_RUNNING: u32 = 0x00008700; // Xanh lá đậm
    const COLOR_STOPPED: u32 = 0x00005FB4; // Cam đậm
    const COLOR_ERROR: u32 = 0x000000C8; // Đỏ

    enum ServerStatus {
        Running(u16),
        Stopped,
        Error(String),
    }

    struct GuiContext {
        rt: Handle,
        state: AppState,
        cfg: AppConfig,
        font: HFONT,
        hicon_small: HICON,
        server_status: ServerStatus,
        shutdown_tx: Option<oneshot::Sender<()>>,
        server_handle: Option<JoinHandle<()>>,
    }

    thread_local! {
        static CTX: RefCell<Option<GuiContext>> = const { RefCell::new(None) };
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn get_control_text(hwnd: HWND, id: i32) -> String {
        let ctrl = GetDlgItem(hwnd, id);
        if ctrl.is_null() {
            return String::new();
        }
        let len = GetWindowTextLengthW(ctrl);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        GetWindowTextW(ctrl, buf.as_mut_ptr(), len + 1);
        String::from_utf16_lossy(&buf[..len as usize])
    }

    unsafe fn set_control_text(hwnd: HWND, id: i32, text: &str) {
        let ctrl = GetDlgItem(hwnd, id);
        if !ctrl.is_null() {
            let w = to_wide(text);
            SetWindowTextW(ctrl, w.as_ptr());
        }
    }

    unsafe fn set_control_enabled(hwnd: HWND, id: i32, enabled: bool) {
        let ctrl = GetDlgItem(hwnd, id);
        if !ctrl.is_null() {
            EnableWindow(ctrl, if enabled { 1 } else { 0 });
        }
    }

    fn get_rt_and_state() -> Option<(Handle, AppState)> {
        CTX.with(|c| {
            c.borrow()
                .as_ref()
                .map(|ctx| (ctx.rt.clone(), ctx.state.clone()))
        })
    }

    fn get_running_port() -> Option<u16> {
        CTX.with(|c| {
            c.borrow().as_ref().and_then(|ctx| {
                if matches!(ctx.server_status, ServerStatus::Running(_)) {
                    Some(ctx.cfg.server_port)
                } else {
                    None
                }
            })
        })
    }

    unsafe fn msg_box(hwnd: HWND, title: &str, msg: &str, is_err: bool) {
        let t = to_wide(title);
        let m = to_wide(msg);
        let flags = MB_OK | if is_err { MB_ICONERROR } else { MB_ICONINFORMATION };
        MessageBoxW(hwnd, m.as_ptr(), t.as_ptr(), flags);
    }

    unsafe fn create_ctrl(
        parent: HWND,
        class: &str,
        text: &str,
        style: u32,
        ex_style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        id: i32,
        font: HFONT,
    ) -> HWND {
        let cls = to_wide(class);
        let txt = to_wide(text);
        let hinst = GetModuleHandleW(null());
        let ctrl = CreateWindowExW(
            ex_style,
            cls.as_ptr(),
            txt.as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            x,
            y,
            w,
            h,
            parent,
            id as isize as _,
            hinst,
            null(),
        );
        if !ctrl.is_null() && !font.is_null() {
            SendMessageW(ctrl, WM_SETFONT, font as WPARAM, 1);
        }
        ctrl
    }

    unsafe fn add_tray_icon(hwnd: HWND, hicon: HICON) {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_UID;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAYICON;
        nid.hIcon = hicon;
        let tip = to_wide(&format!("TimeCore Attendance v{}", APP_VERSION));
        let copy_len = tip.len().min(nid.szTip.len());
        nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
        Shell_NotifyIconW(NIM_ADD, &mut nid);
    }

    unsafe fn remove_tray_icon(hwnd: HWND) {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_UID;
        Shell_NotifyIconW(NIM_DELETE, &mut nid);
    }

    unsafe fn open_web_ui(port: u16) {
        let url = to_wide(&format!("http://localhost:{}", port));
        let verb = to_wide("open");
        ShellExecuteW(null_mut(), verb.as_ptr(), url.as_ptr(), null(), null(), SW_SHOW);
    }

    unsafe fn apply_server_ui_state(hwnd: HWND, ctx: &GuiContext) {
        let is_running = matches!(ctx.server_status, ServerStatus::Running(_));
        let inputs_enabled = !is_running;

        for id in [
            ID_EDIT_DB_PATH,
            ID_BTN_BROWSE_DB,
            ID_BTN_CONNECT_DB,
            ID_EDIT_PORT,
            ID_BTN_SAVE_PORT,
            ID_EDIT_ADMIN_PASS,
            ID_BTN_CHANGE_PASS,
            ID_CHK_AUTOSTART,
            ID_CHK_MINIMIZE_CLOSE,
        ] {
            set_control_enabled(hwnd, id, inputs_enabled);
        }

        set_control_enabled(hwnd, ID_BTN_OPEN_WEB, is_running);
        set_control_text(
            hwnd,
            ID_BTN_START_STOP,
            if is_running { "Stop Server" } else { "Start Server" },
        );

        let status_text = match &ctx.server_status {
            ServerStatus::Running(port) => {
                format!("● Đang chạy: http://localhost:{}  |  v{}", port, APP_VERSION)
            }
            ServerStatus::Stopped => {
                format!("● Đã dừng (Port: {})  |  v{}", ctx.cfg.server_port, APP_VERSION)
            }
            ServerStatus::Error(err) => format!("● Lỗi: {}", err),
        };
        set_control_text(hwnd, ID_LBL_STATUS, &status_text);

        let lbl = GetDlgItem(hwnd, ID_LBL_STATUS);
        if !lbl.is_null() {
            InvalidateRect(lbl, null(), 1);
        }
    }

    unsafe fn start_server(hwnd: HWND, ctx: &mut GuiContext) {
        if matches!(ctx.server_status, ServerStatus::Running(_)) {
            return;
        }

        let port_raw = get_control_text(hwnd, ID_EDIT_PORT).trim().to_string();
        let port = match port_raw.parse::<u16>() {
            Ok(p) if p >= 1 => p,
            _ => {
                ctx.server_status =
                    ServerStatus::Error("Cổng (Port) phải là số từ 1 đến 65535".to_string());
                apply_server_ui_state(hwnd, ctx);
                return;
            }
        };

        let addr = SocketAddr::from(([0, 0, 0, 0], port));
        let bind_res = ctx
            .rt
            .block_on(async move { tokio::net::TcpListener::bind(addr).await });

        let listener = match bind_res {
            Ok(l) => l,
            Err(e) => {
                ctx.server_status =
                    ServerStatus::Error(format!("Không thể mở cổng {} ({})", port, e));
                apply_server_ui_state(hwnd, ctx);
                return;
            }
        };

        ctx.cfg.server_port = port;
        let _ = ctx.cfg.save(&AppConfig::config_file_path());

        let app = build_app(ctx.state.clone());
        let (tx, rx) = oneshot::channel::<()>();
        let handle = ctx.rt.spawn(async move {
            tracing::info!(
                "TimeCore Attendance v{} đang chạy tại http://localhost:{}",
                APP_VERSION,
                port
            );
            let server = axum::serve(listener, app).with_graceful_shutdown(async move {
                let _ = rx.await;
            });
            if let Err(e) = server.await {
                tracing::error!("Lỗi chạy Web Server: {}", e);
            }
        });

        ctx.shutdown_tx = Some(tx);
        ctx.server_handle = Some(handle);
        ctx.server_status = ServerStatus::Running(port);
        apply_server_ui_state(hwnd, ctx);
    }

    unsafe fn stop_server(hwnd: HWND, ctx: &mut GuiContext) {
        if let Some(tx) = ctx.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = ctx.server_handle.take() {
            let abort_handle = handle.abort_handle();
            let finished = ctx.rt.block_on(async move {
                tokio::time::timeout(Duration::from_millis(500), handle).await
            });
            if finished.is_err() {
                abort_handle.abort();
            }
        }
        ctx.server_status = ServerStatus::Stopped;
        apply_server_ui_state(hwnd, ctx);
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_CREATE => {
                let init_vals = CTX.with(|c| {
                    c.borrow().as_ref().map(|ctx| {
                        (
                            ctx.font,
                            ctx.hicon_small,
                            ctx.cfg.db_path.clone(),
                            ctx.cfg.server_port,
                            ctx.cfg.minimize_to_tray_on_close,
                        )
                    })
                });
                if let Some((f, hicon_small, db_path, server_port, minimize_to_tray)) = init_vals {
                    SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, hicon_small as LPARAM);

                    // GroupBox 1: Kết nối DB & Mạng
                    create_ctrl(hwnd, "BUTTON", "Cơ sở dữ liệu (SQLite) && Mạng", BS_GROUPBOX as u32, 0, 12, 10, 452, 126, 0, f);
                    create_ctrl(hwnd, "STATIC", "Đường dẫn DB:", 0, 0, 24, 36, 95, 20, 0, f);
                    create_ctrl(hwnd, "EDIT", &db_path, (ES_AUTOHSCROLL as u32) | WS_TABSTOP | WS_BORDER, 0, 120, 33, 250, 22, ID_EDIT_DB_PATH, f);
                    create_ctrl(hwnd, "BUTTON", "Chọn...", (BS_PUSHBUTTON as u32) | WS_TABSTOP, 0, 376, 32, 74, 24, ID_BTN_BROWSE_DB, f);
                    create_ctrl(hwnd, "BUTTON", "Kiểm tra && Kết nối DB", (BS_PUSHBUTTON as u32) | WS_TABSTOP, 0, 120, 64, 160, 26, ID_BTN_CONNECT_DB, f);

                    create_ctrl(hwnd, "STATIC", "Cổng Web (Port):", 0, 0, 24, 102, 100, 20, 0, f);
                    create_ctrl(
                        hwnd,
                        "EDIT",
                        &server_port.to_string(),
                        (ES_NUMBER as u32) | (ES_AUTOHSCROLL as u32) | WS_TABSTOP | WS_BORDER,
                        0,
                        130,
                        99,
                        80,
                        22,
                        ID_EDIT_PORT,
                        f,
                    );
                    create_ctrl(hwnd, "STATIC", "(1 - 65535)", 0, 0, 216, 102, 72, 20, 0, f);
                    create_ctrl(hwnd, "BUTTON", "Cập nhật Port", (BS_PUSHBUTTON as u32) | WS_TABSTOP, 0, 294, 97, 106, 25, ID_BTN_SAVE_PORT, f);

                    // GroupBox 2: Đổi mật khẩu Admin (nhập 1 lần)
                    create_ctrl(hwnd, "BUTTON", "Đổi mật khẩu đăng nhập Admin (Web UI)", BS_GROUPBOX as u32, 0, 12, 144, 452, 66, 0, f);
                    create_ctrl(hwnd, "STATIC", "Mật khẩu mới:", 0, 0, 24, 172, 95, 20, 0, f);
                    create_ctrl(hwnd, "EDIT", "", (ES_PASSWORD as u32) | (ES_AUTOHSCROLL as u32) | WS_TABSTOP | WS_BORDER, 0, 120, 169, 200, 22, ID_EDIT_ADMIN_PASS, f);
                    create_ctrl(hwnd, "BUTTON", "Cập nhật mật khẩu", (BS_PUSHBUTTON as u32) | WS_TABSTOP, 0, 328, 167, 122, 26, ID_BTN_CHANGE_PASS, f);

                    // GroupBox 3: Hệ thống
                    create_ctrl(hwnd, "BUTTON", "Tùy chọn Hệ thống", BS_GROUPBOX as u32, 0, 12, 218, 452, 86, 0, f);
                    let chk_auto = create_ctrl(hwnd, "BUTTON", "Tự khởi động cùng Windows (Auto Start)", (BS_AUTOCHECKBOX as u32) | WS_TABSTOP, 0, 24, 242, 320, 22, ID_CHK_AUTOSTART, f);
                    SendMessageW(chk_auto, BM_SETCHECK, if is_auto_start_enabled() { 1 } else { 0 }, 0);

                    let chk_min = create_ctrl(hwnd, "BUTTON", "Thu nhỏ xuống khay hệ thống khi bấm Đóng (X)", (BS_AUTOCHECKBOX as u32) | WS_TABSTOP, 0, 24, 270, 360, 22, ID_CHK_MINIMIZE_CLOSE, f);
                    SendMessageW(chk_min, BM_SETCHECK, if minimize_to_tray { 1 } else { 0 }, 0);

                    // Status & Footer Actions
                    create_ctrl(hwnd, "STATIC", "", 0, 0, 14, 314, 450, 22, ID_LBL_STATUS, f);
                    create_ctrl(hwnd, "BUTTON", "Start Server", (BS_PUSHBUTTON as u32) | WS_TABSTOP, 0, 12, 344, 110, 28, ID_BTN_START_STOP, f);
                    create_ctrl(hwnd, "BUTTON", "Mở Web UI", (BS_PUSHBUTTON as u32) | WS_TABSTOP, 0, 226, 344, 92, 28, ID_BTN_OPEN_WEB, f);
                    create_ctrl(hwnd, "BUTTON", "Thu nhỏ", (BS_PUSHBUTTON as u32) | WS_TABSTOP, 0, 324, 344, 68, 28, ID_BTN_TO_TRAY, f);
                    create_ctrl(hwnd, "BUTTON", "Thoát", (BS_PUSHBUTTON as u32) | WS_TABSTOP, 0, 398, 344, 66, 28, ID_BTN_EXIT, f);

                    add_tray_icon(hwnd, hicon_small);

                    // Luôn tự động Start Web Server khi mở app
                    CTX.with(|c| {
                        if let Some(ctx) = c.borrow_mut().as_mut() {
                            start_server(hwnd, ctx);
                        }
                    });
                }
                0
            }
            WM_CTLCOLORSTATIC => {
                let target_hwnd = lparam as HWND;
                let status_hwnd = GetDlgItem(hwnd, ID_LBL_STATUS);
                if !status_hwnd.is_null() && target_hwnd == status_hwnd {
                    let hdc = wparam as HDC;
                    SetBkMode(hdc, TRANSPARENT as i32);
                    let color = CTX.with(|c| {
                        c.try_borrow()
                            .ok()
                            .and_then(|r| {
                                r.as_ref().map(|ctx| match ctx.server_status {
                                    ServerStatus::Running(_) => COLOR_RUNNING,
                                    ServerStatus::Error(_) => COLOR_ERROR,
                                    ServerStatus::Stopped => COLOR_STOPPED,
                                })
                            })
                            .unwrap_or(COLOR_STOPPED)
                    });
                    SetTextColor(hdc, color);
                    return GetSysColorBrush(COLOR_BTNFACE) as LRESULT;
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_COMMAND => {
                let id = (wparam & 0xFFFF) as i32;

                match id {
                    ID_BTN_START_STOP => {
                        CTX.with(|c| {
                            if let Some(ctx) = c.borrow_mut().as_mut() {
                                if matches!(ctx.server_status, ServerStatus::Running(_)) {
                                    stop_server(hwnd, ctx);
                                } else {
                                    start_server(hwnd, ctx);
                                }
                            }
                        });
                    }
                    ID_BTN_BROWSE_DB => {
                        let mut file_buf = [0u16; 512];
                        let filter = to_wide("SQLite Database (*.db)\0*.db\0Tất cả (*.*)\0*.*\0\0");
                        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
                        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
                        ofn.hwndOwner = hwnd;
                        ofn.lpstrFilter = filter.as_ptr();
                        ofn.lpstrFile = file_buf.as_mut_ptr();
                        ofn.nMaxFile = file_buf.len() as u32;
                        ofn.Flags = OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY;
                        if GetOpenFileNameW(&mut ofn) != 0 {
                            let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
                            let path = String::from_utf16_lossy(&file_buf[..end]);
                            set_control_text(hwnd, ID_EDIT_DB_PATH, &path);
                        }
                    }
                    ID_BTN_CONNECT_DB => {
                        let db_path = get_control_text(hwnd, ID_EDIT_DB_PATH).trim().to_string();
                        if db_path.is_empty() {
                            msg_box(hwnd, "Lỗi", "Đường dẫn DB không được để trống!", true);
                            return 0;
                        }
                        let Some((rt, state)) = get_rt_and_state() else { return 0; };
                        let res = rt.block_on(init_db(&db_path));
                        match res {
                            Ok(new_pool) => {
                                let state_pool = state.pool.clone();
                                rt.block_on(async {
                                    let mut guard = state_pool.write().await;
                                    *guard = new_pool;
                                });
                                CTX.with(|c| {
                                    if let Some(ctx) = c.borrow_mut().as_mut() {
                                        ctx.cfg.db_path = db_path;
                                        let _ = ctx.cfg.save(&AppConfig::config_file_path());
                                    }
                                });
                                msg_box(hwnd, "Thành công", "Kết nối cơ sở dữ liệu SQLite thành công!", false);
                            }
                            Err(e) => {
                                msg_box(hwnd, "Lỗi kết nối DB", &e.to_string(), true);
                            }
                        }
                    }
                    ID_BTN_SAVE_PORT => {
                        let port_raw = get_control_text(hwnd, ID_EDIT_PORT).trim().to_string();
                        let port = match port_raw.parse::<u16>() {
                            Ok(p) if p >= 1 => p,
                            _ => {
                                msg_box(hwnd, "Cảnh báo", "Cổng (Port) phải là số từ 1 đến 65535!", true);
                                return 0;
                            }
                        };
                        let save_res = CTX.with(|c| {
                            c.borrow_mut().as_mut().map(|ctx| {
                                ctx.cfg.server_port = port;
                                let r = ctx.cfg.save(&AppConfig::config_file_path());
                                if r.is_ok() {
                                    apply_server_ui_state(hwnd, ctx);
                                }
                                r
                            })
                        });
                        match save_res {
                            Some(Ok(_)) => msg_box(
                                hwnd,
                                "Thành công",
                                &format!("Đã lưu cổng Web ({}) vào config.json!", port),
                                false,
                            ),
                            Some(Err(e)) => msg_box(hwnd, "Lỗi lưu cấu hình", &e.to_string(), true),
                            None => {}
                        }
                    }
                    ID_BTN_CHANGE_PASS => {
                        let p1 = get_control_text(hwnd, ID_EDIT_ADMIN_PASS);
                        if p1.len() < 4 {
                            msg_box(hwnd, "Cảnh báo", "Mật khẩu mới tối thiểu 4 ký tự!", true);
                            return 0;
                        }
                        let Some((rt, state)) = get_rt_and_state() else { return 0; };
                        let res = rt.block_on(async {
                            let pool = state.get_pool().await;
                            update_admin_password(&pool, &p1).await
                        });
                        match res {
                            Ok(_) => {
                                set_control_text(hwnd, ID_EDIT_ADMIN_PASS, "");
                                msg_box(hwnd, "Thành công", "Đã cập nhật mật khẩu tài khoản admin!", false);
                            }
                            Err(e) => {
                                msg_box(hwnd, "Lỗi", &e.to_string(), true);
                            }
                        }
                    }
                    ID_CHK_AUTOSTART => {
                        let chk = GetDlgItem(hwnd, ID_CHK_AUTOSTART);
                        let checked = SendMessageW(chk, BM_GETCHECK, 0, 0) == 1;
                        if let Err(e) = set_auto_start(checked) {
                            msg_box(hwnd, "Lỗi Registry", &e.to_string(), true);
                            SendMessageW(chk, BM_SETCHECK, if !checked { 1 } else { 0 }, 0);
                        }
                    }
                    ID_CHK_MINIMIZE_CLOSE => {
                        let chk = GetDlgItem(hwnd, ID_CHK_MINIMIZE_CLOSE);
                        let checked = SendMessageW(chk, BM_GETCHECK, 0, 0) == 1;
                        CTX.with(|c| {
                            if let Some(ctx) = c.borrow_mut().as_mut() {
                                ctx.cfg.minimize_to_tray_on_close = checked;
                                let _ = ctx.cfg.save(&AppConfig::config_file_path());
                            }
                        });
                    }
                    ID_BTN_OPEN_WEB => {
                        if let Some(port) = get_running_port() {
                            open_web_ui(port);
                        }
                    }
                    ID_BTN_TO_TRAY => {
                        ShowWindow(hwnd, SW_HIDE);
                    }
                    ID_BTN_EXIT => {
                        remove_tray_icon(hwnd);
                        DestroyWindow(hwnd);
                    }
                    _ if id as usize == ID_TRAY_EXIT => {
                        remove_tray_icon(hwnd);
                        DestroyWindow(hwnd);
                    }
                    _ if id as usize == ID_TRAY_SHOW => {
                        ShowWindow(hwnd, SW_RESTORE);
                        ShowWindow(hwnd, SW_SHOW);
                        SetForegroundWindow(hwnd);
                    }
                    _ if id as usize == ID_TRAY_WEB => {
                        if let Some(port) = get_running_port() {
                            open_web_ui(port);
                        } else {
                            msg_box(hwnd, "Thông báo", "Web Server đang dừng. Hãy mở cửa sổ cấu hình và bấm Start Server.", true);
                        }
                    }
                    _ => {}
                }
                0
            }
            WM_SYSCOMMAND => {
                if (wparam & 0xFFF0) == SC_MINIMIZE as usize {
                    ShowWindow(hwnd, SW_HIDE);
                    return 0;
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_CLOSE => {
                let min_on_close = CTX.with(|c| {
                    c.borrow()
                        .as_ref()
                        .map(|ctx| ctx.cfg.minimize_to_tray_on_close)
                        .unwrap_or(true)
                });
                if min_on_close {
                    ShowWindow(hwnd, SW_HIDE);
                    return 0;
                }
                remove_tray_icon(hwnd);
                DestroyWindow(hwnd);
                0
            }
            WM_TRAYICON => {
                let ev = (lparam & 0xFFFF) as u32;
                if ev == WM_LBUTTONDBLCLK {
                    ShowWindow(hwnd, SW_RESTORE);
                    ShowWindow(hwnd, SW_SHOW);
                    SetForegroundWindow(hwnd);
                } else if ev == WM_RBUTTONUP {
                    let hmenu = CreatePopupMenu();
                    let t_show = to_wide("Mở cửa sổ cấu hình");
                    let t_web = to_wide("Mở Web UI (Trình duyệt)");
                    let t_exit = to_wide("Thoát hẳn ứng dụng");
                    AppendMenuW(hmenu, MF_STRING, ID_TRAY_SHOW, t_show.as_ptr());
                    AppendMenuW(hmenu, MF_STRING, ID_TRAY_WEB, t_web.as_ptr());
                    AppendMenuW(hmenu, MF_SEPARATOR, 0, null());
                    AppendMenuW(hmenu, MF_STRING, ID_TRAY_EXIT, t_exit.as_ptr());
                    let mut pt = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut pt);
                    SetForegroundWindow(hwnd);
                    TrackPopupMenu(hmenu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, null());
                    DestroyMenu(hmenu);
                }
                0
            }
            WM_DESTROY => {
                remove_tray_icon(hwnd);
                if let Some(mut ctx) = CTX.with(|c| c.borrow_mut().take()) {
                    stop_server(hwnd, &mut ctx);
                    let mgr = ctx.state.device_manager.clone();
                    ctx.rt.block_on(mgr.close_all());
                    if !ctx.font.is_null() {
                        DeleteObject(ctx.font as _);
                    }
                }
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn run_gui(rt: Handle, state: AppState, cfg: AppConfig) {
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_STANDARD_CLASSES,
            };
            InitCommonControlsEx(&icc);

            let hinst = GetModuleHandleW(null());
            // winres nhúng icon chính với resource ID = 1
            let mut hicon_big = LoadImageW(
                hinst,
                1 as usize as *const u16,
                IMAGE_ICON,
                32,
                32,
                LR_DEFAULTCOLOR | LR_SHARED,
            ) as HICON;
            if hicon_big.is_null() {
                hicon_big = LoadIconW(null_mut(), IDI_APPLICATION);
            }

            let mut hicon_small = LoadImageW(
                hinst,
                1 as usize as *const u16,
                IMAGE_ICON,
                16,
                16,
                LR_DEFAULTCOLOR | LR_SHARED,
            ) as HICON;
            if hicon_small.is_null() {
                hicon_small = hicon_big;
            }

            let font_name = to_wide("Segoe UI");
            let mut font = CreateFontW(
                -13,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                0,
                0,
                font_name.as_ptr(),
            );
            if font.is_null() {
                font = GetStockObject(DEFAULT_GUI_FONT) as HFONT;
            }

            CTX.with(|c| {
                *c.borrow_mut() = Some(GuiContext {
                    rt,
                    state,
                    cfg,
                    font,
                    hicon_small,
                    server_status: ServerStatus::Stopped,
                    shutdown_tx: None,
                    server_handle: None,
                });
            });

            let class_name = to_wide("TimeCoreAttendanceGui");
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: hicon_big,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: (COLOR_BTNFACE + 1) as isize as _,
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&wc);

            let title = to_wide(&format!("TimeCore Attendance v{}", APP_VERSION));
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                492,
                424,
                null_mut(),
                null_mut(),
                hinst,
                null(),
            );
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as WPARAM, hicon_big as LPARAM);

            ShowWindow(hwnd, SW_SHOW);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::process::exit(0);
        }
    }
}

#[cfg(not(windows))]
mod win_gui {
    use crate::app_config::AppConfig;
    use crate::state::AppState;
    use tokio::runtime::Handle;
    pub fn run_gui(_rt: Handle, _state: AppState, _cfg: AppConfig) {}
}

pub use win_gui::run_gui;
