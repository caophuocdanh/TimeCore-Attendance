# TimeCore Attendance

Ứng dụng quản lý chấm công và đồng bộ máy chấm công chạy trên Windows, kết hợp **Desktop GUI (Windows native + System Tray)** và **Web UI nội bộ** (Axum + SQLite).

> **Lưu ý phát hành:** Phần mềm và tài liệu này **chỉ lưu hành nội bộ**, không phát hành theo bất kỳ giấy phép mã nguồn mở nào.

---

## Mục lục

- [Tính năng chính](#tính-năng-chính)
- [Công nghệ sử dụng](#công-nghệ-sử-dụng)
- [Cấu trúc thư mục](#cấu-trúc-thư-mục)
- [Hướng dẫn cho Người dùng cuối (Windows)](#hướng-dẫn-cho-người-dùng-cuối-windows)
- [Hướng dẫn cho Quản trị viên & Cấu hình](#hướng-dẫn-cho-quản-trị-viên--cấu-hình)
- [Hướng dẫn cho Lập trình viên (Build & Phát triển)](#hướng-dẫn-cho-lập-trình-viên-build--phát-triển)
- [Tổng quan API & Cơ sở dữ liệu](#tổng-quan-api--cơ-sở-dữ-liệu)
- [Xử lý sự cố thường gặp](#xử-lý-sự-cố-thường-gặp)
- [Bản quyền & Lưu hành](#bản-quyền--lưu-hành)

---

## Tính năng chính

- **Quản lý máy chấm công**
  - Hỗ trợ giao tiếp máy chấm công **ZKTeco** (IP/Domain, cổng mặc định `4370`, Comm Key).
  - *Lưu ý:* Driver **Hikvision** và **Dahua** hiện đang ở trạng thái khung chờ nâng cấp (chưa kích hoạt).
  - Quét thiết bị trong mạng LAN, kiểm tra kết nối trực tuyến, xem thông tin thiết bị, đồng bộ thời gian máy chấm công.
- **Đồng bộ nhân viên & sinh trắc học**
  - Tải danh sách nhân viên từ máy chấm công về phần mềm và đẩy nhân viên từ phần mềm lên máy chấm công.
  - Lưu trữ dữ liệu sinh trắc học: vân tay (`0..9`), khuôn mặt, ảnh chụp từ máy, số thẻ, mật khẩu thiết bị và phân quyền trên máy.
  - Hỗ trợ xóa mềm nhân viên, khôi phục hoặc xóa vĩnh viễn; xóa người dùng trên thiết bị.
- **Quản lý phòng ban & dữ liệu công**
  - Quản lý danh sách phòng ban.
  - Tải dữ liệu chấm công thủ công hoặc tự động theo lịch (chu kỳ theo phút hoặc các khung giờ cố định trong ngày).
  - Chống trùng lặp log chấm công theo cặp `emp_code` + `punch_time`; hỗ trợ thêm/sửa/xóa chấm công thủ công có ghi chú.
- **Báo cáo & Xuất Excel**
  - Xem báo cáo chấm công theo **ngày**, theo **tháng**, và chi tiết theo **từng nhân viên**.
  - Xuất file Excel (`.xlsx`) cho danh sách nhân viên, báo cáo ngày, báo cáo tháng và báo cáo cá nhân.
- **Sao lưu, bảo mật & giám sát**
  - Sao lưu & khôi phục dữ liệu người dùng/sinh trắc học từ máy chấm công (thủ công hoặc tự động theo lịch, giới hạn số bản lưu).
  - Tải bản sao lưu cơ sở dữ liệu SQLite trực tiếp từ Web UI.
  - Đăng nhập Web UI bằng JWT, mật khẩu mã hóa Argon2, phân quyền `admin` / `user`, ghi nhật ký thao tác (`audit_logs`) và lịch sử đồng bộ (`sync_histories`).
- **Tiện ích Windows Desktop**
  - Chạy nền ở khay hệ thống (System Tray), tùy chọn thu nhỏ xuống khay khi bấm Đóng (`X`).
  - Tùy chọn tự khởi động cùng Windows (Auto Start).
  - Cho phép chọn/kết nối lại file SQLite và đổi mật khẩu `admin` trực tiếp từ cửa sổ Desktop.

---

## Công nghệ sử dụng

| Thành phần | Công nghệ / Thư viện |
| --- | --- |
| Ngôn ngữ | Rust (Edition 2021) |
| Web Framework & Runtime | `axum` 0.7, `tokio` 1, `tower-http` 0.6 |
| Cơ sở dữ liệu | SQLite thông qua `sqlx` 0.8 (WAL mode, auto-migrate) |
| Bảo mật & Xác thực | `argon2` 0.5, `jsonwebtoken` 9 |
| Xuất Excel & Nén | `rust_xlsxwriter` 0.80, `zip` 2 |
| Windows Desktop GUI | `windows-sys` 0.59, `winres` 0.1 |
| Frontend Web UI | HTML, CSS, JavaScript thuần (`static/`) |
| Logging | `tracing`, `tracing-subscriber` |

---

## Cấu trúc thư mục

```text
TimeCore-Attendance/
├── .cargo/
│   └── config.toml          # Cấu hình target-dir khi build Cargo
├── assets/
│   ├── app.ico              # Biểu tượng ứng dụng Windows
│   └── app.manifest         # Windows application manifest
├── migrations/              # Các file SQLite migration (chạy tự động khi khởi động)
│   ├── 0001_init.sql
│   ├── 0002_departments_and_biometrics.sql
│   ├── 0003_employee_name_ascii.sql
│   ├── 0004_employee_soft_delete.sql
│   ├── 0005_default_department.sql
│   └── 0006_remove_mock_devices.sql
├── src/
│   ├── auth/                # Đăng nhập, JWT, quản lý tài khoản người dùng
│   ├── device_driver/       # Driver máy chấm công (ZKTeco, Hikvision/Dahua khung chờ, manager)
│   ├── gui/                 # Giao diện Windows native, System Tray, Auto Start
│   ├── routes/              # REST API endpoints (thiết bị, nhân viên, công, báo cáo, backup...)
│   ├── app_config.rs        # Đọc/ghi config.json và APP_VERSION
│   ├── db.rs                # Khởi tạo SQLite, chạy migration, tạo admin mặc định
│   ├── scheduler.rs         # Tác vụ nền tự động tải công & sao lưu thiết bị
│   ├── server.rs            # Khởi tạo Axum Router và phục vụ thư mục static/
│   ├── state.rs             # AppState dùng chung
│   ├── lib.rs               # Khai báo module của crate
│   └── main.rs              # Điểm vào ứng dụng (Web Server + Scheduler + Windows GUI)
├── static/                  # Giao diện Web UI (index.html, login.html, css/, js/)
├── build.rs                 # Sinh APP_VERSION (yy.mmdd.hhMM) & nhúng resource Windows
└── Cargo.toml               # Khai báo package `timecore-attendance` và dependencies
```

---

## Hướng dẫn cho Người dùng cuối (Windows)

### 1. Chuẩn bị trước khi chạy
Đảm bảo thư mục chứa file thực thi `.exe` có kèm thư mục `static/` nằm cùng cấp:

```text
ThuMucUngDung/
├── timecore-attendance.exe
└── static/
    ├── index.html
    ├── login.html
    ├── css/
    └── js/
```

### 2. Khởi chạy và sử dụng cửa sổ Desktop
1. Chạy file `timecore-attendance.exe`.
2. Trên cửa sổ **TimeCore Attendance**, bạn có thể:
   - **Kết nối Cơ sở dữ liệu (SQLite):** Xem hoặc nhấn **Chọn...** để trỏ tới file `.db` khác, sau đó nhấn **Kiểm tra & Kết nối DB**.
   - **Đổi mật khẩu đăng nhập Admin (Web UI):** Nhập mật khẩu mới (tối thiểu 4 ký tự) và nhấn **Cập nhật mật khẩu**.
   - **Tùy chọn Hệ thống:** Bật/tắt **Tự khởi động cùng Windows (Auto Start)** và **Thu nhỏ xuống khay hệ thống khi bấm Đóng (X)**.
   - Nhấn **Mở Web UI** để mở trình duyệt tới giao diện quản lý.
   - Khi thu nhỏ, ứng dụng chạy ngầm ở **khay hệ thống (System Tray)**; nhấp đúp hoặc nhấp chuột phải vào biểu tượng khay để mở lại cửa sổ, mở Web UI hoặc thoát hẳn.

### 3. Đăng nhập Web UI lần đầu
- Địa chỉ mặc định: `http://localhost:8080`
- Tài khoản quản trị mặc định được tự động tạo khi khởi tạo database mới:
  - **Tên đăng nhập:** `admin`
  - **Mật khẩu:** `admin123`
- **Khuyến nghị:** Đổi mật khẩu `admin` ngay sau lần đăng nhập đầu tiên (qua Web UI hoặc cửa sổ Desktop).

---

## Hướng dẫn cho Quản trị viên & Cấu hình

### File `config.json`
Khi khởi động lần đầu, ứng dụng tự động tạo file `config.json` (cùng thư mục với file `.exe`, hoặc tại thư mục làm việc hiện tại khi chạy bằng `cargo run`):

```json
{
  "db_path": "data/attendance.db",
  "server_port": 8080,
  "jwt_secret": "<chuoi-hex-64-ky-tu-tu-sinh>",
  "minimize_to_tray_on_close": true
}
```

- `db_path`: Đường dẫn tới file cơ sở dữ liệu SQLite (tự tạo thư mục cha và file DB nếu chưa có).
- `server_port`: Cổng HTTP cho Web Server (mặc định `8080`, lắng nghe trên `0.0.0.0`).
- `jwt_secret`: Khóa bí mật ký token JWT (tự sinh ngẫu nhiên khi tạo `config.json`).
- `minimize_to_tray_on_close`: `true` để thu nhỏ xuống khay hệ thống khi bấm nút đóng cửa sổ Desktop.

### Thiết lập vận hành trong Web UI
Một số cấu hình mặc định lưu trong bảng `settings` của SQLite (có thể chỉnh sửa trong mục Cài đặt trên Web UI):
- `split_time`: `12:00` (mốc giờ phân tách ca/vào-ra).
- `auto_sync_enabled`: `false` (bật/tắt tự động tải công).
- `auto_sync_mode`: `interval` hoặc `fixed_times` (mặc định chu kỳ `30` phút hoặc các mốc `08:30,12:30,17:45`).
- `device_idle_timeout_minutes`: `5` (tự ngắt kết nối máy chấm công khi nhàn rỗi).
- `auto_backup_device_enabled`: `false` (tự động sao lưu máy chấm công lúc `23:00`, giữ tối đa `10` bản).

### Sao lưu dữ liệu
- Dữ liệu chính nằm trong file SQLite (`data/attendance.db` theo mặc định). Nên sao lưu định kỳ file `.db` này (hoặc tải bản backup trực tiếp qua chức năng sao lưu DB trên Web UI).

---

## Hướng dẫn cho Lập trình viên (Build & Phát triển)

### Yêu cầu môi trường
- **Rust toolchain** (hỗ trợ Rust Edition 2021).
- **Hệ điều hành Windows** (khi build bản đầy đủ kèm Win32 GUI và nhúng resource `winres` trong `build.rs`; cần MSVC build tools / Windows SDK).

### Thư mục build Cargo
File [.cargo/config.toml](file:///D:/Project/TimeCore-Attendance/.cargo/config.toml) sử dụng thư mục `target/` mặc định trong gốc dự án. Nếu muốn chuyển thư mục build ra ổ đĩa khác, bạn có thể bỏ comment và chỉnh `target-dir` trong file này hoặc đặt biến môi trường `CARGO_TARGET_DIR`.

### Các lệnh thường dùng
```powershell
# Kiểm tra biên dịch
cargo check

# Chạy ở chế độ phát triển (dev)
cargo run

# Chạy unit tests
cargo test

# Build bản phát hành (release)
cargo build --release
```

### Đóng gói phát hành nội bộ
Bạn có thể chạy nhanh script [build.cmd](file:///D:/Project/TimeCore-Attendance/build.cmd) để tự động build bản release và đóng gói vào thư mục `dist/` (gồm `timecore-attendance.exe` và thư mục `static/`), hoặc chạy thủ công `cargo build --release` rồi lấy file `timecore-attendance.exe` trong `target/release/` đặt cùng cấp với thư mục `static/`.

> **Ghi chú về version:** `build.rs` tự động cập nhật `APP_VERSION` theo thời gian thực khi build với định dạng `yy.mmdd.hhMM`.

---

## Tổng quan API & Cơ sở dữ liệu

- **Cơ sở dữ liệu:** SQLite chạy ở chế độ `WAL` và bật `foreign_keys`. Các file SQL trong `migrations/` được thực thi tự động qua `sqlx::migrate!("./migrations")` mỗi lần khởi động.
- **Nhóm API chính** (phục vụ bởi Axum tại `http://localhost:<server_port>`):
  - `/api/auth/*`, `/api/users/*` — Đăng nhập, thông tin phiên, đổi mật khẩu, quản lý người dùng.
  - `/api/dashboard/summary` — Thống kê tổng quan.
  - `/api/devices/*`, `/api/sync-histories` — Quản lý máy chấm công, quét LAN, đồng bộ nhân viên/công, lịch sử đồng bộ.
  - `/api/employees/*`, `/api/departments/*` — Nhân viên, sinh trắc học, xuất Excel nhân viên, phòng ban.
  - `/api/attendance/logs/*` — Tra cứu và chấm công thủ công.
  - `/api/reports/*` — Báo cáo ngày, tháng, cá nhân và xuất Excel.
  - `/api/device-backups/*` — Sao lưu & khôi phục dữ liệu thiết bị.
  - `/api/settings`, `/api/version`, `/api/system/backup-db`, `/api/audit-logs` — Cấu hình, phiên bản, sao lưu DB, nhật ký hệ thống.

---

## Xử lý sự cố thường gặp

1. **Mở Web UI báo trang trống hoặc không tải được giao diện:**
   - Kiểm tra xem thư mục `static/` có nằm cùng cấp với file `.exe` (hoặc tại thư mục chạy `cargo run`) hay không.
2. **Không khởi động được Web Server / lỗi mở cổng:**
   - Cổng `8080` có thể đang bị ứng dụng khác chiếm dụng. Đóng ứng dụng chiếm cổng hoặc đổi `server_port` trong `config.json` rồi khởi động lại.
3. **Không kết nối được máy chấm công:**
   - Kiểm tra địa chỉ IP/Domain, cổng (mặc định `4370` với ZKTeco), `comm_key`, và đảm bảo Windows Firewall không chặn kết nối mạng LAN tới thiết bị.
   - Xác nhận thiết bị đang dùng driver `zkteco` (driver `hikvision` và `dahua` hiện chưa kích hoạt).

---

## Bản quyền & Lưu hành

- **Không áp dụng giấy phép mã nguồn mở (No License).**
- Phần mềm, mã nguồn và tài liệu này thuộc quyền sử dụng và **lưu hành nội bộ**. Nghiêm cấm sao chép, phân phối lại hoặc sử dụng ngoài phạm vi nội bộ khi chưa có sự cho phép.
