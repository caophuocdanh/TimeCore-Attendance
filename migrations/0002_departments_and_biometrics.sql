-- Bảng phòng ban
CREATE TABLE IF NOT EXISTS departments (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    description TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

-- Mở rộng bảng nhân viên với thông tin máy chấm công (quyền, thẻ, mật khẩu, ảnh)
ALTER TABLE employees ADD COLUMN department_id INTEGER REFERENCES departments(id) ON DELETE SET NULL;
ALTER TABLE employees ADD COLUMN device_privilege INTEGER NOT NULL DEFAULT 0;
ALTER TABLE employees ADD COLUMN card_number TEXT NOT NULL DEFAULT '';
ALTER TABLE employees ADD COLUMN device_password TEXT NOT NULL DEFAULT '';
ALTER TABLE employees ADD COLUMN photo_base64 TEXT NOT NULL DEFAULT '';

-- Bảng lưu vân tay nhân viên (0..9)
CREATE TABLE IF NOT EXISTS employee_fingerprints (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    emp_code TEXT NOT NULL,
    finger_index INTEGER NOT NULL CHECK (finger_index >= 0 AND finger_index <= 9),
    template_data BLOB NOT NULL,
    valid INTEGER NOT NULL DEFAULT 1,
    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
    UNIQUE(emp_code, finger_index)
);

-- Bảng lưu sinh trắc học khác (khuôn mặt, ảnh chụp từ máy)
CREATE TABLE IF NOT EXISTS employee_biometrics (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    emp_code TEXT NOT NULL,
    bio_type TEXT NOT NULL CHECK (bio_type IN ('face', 'photo')),
    bio_index INTEGER NOT NULL DEFAULT 0,
    data BLOB NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
    UNIQUE(emp_code, bio_type, bio_index)
);

-- Bảng lưu lịch sử backup user/data máy chấm công theo chuẩn máy
CREATE TABLE IF NOT EXISTS device_backups (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    device_id INTEGER REFERENCES devices(id) ON DELETE SET NULL,
    device_name TEXT NOT NULL,
    driver_type TEXT NOT NULL,
    file_path TEXT NOT NULL,
    employee_count INTEGER NOT NULL DEFAULT 0,
    fingerprint_count INTEGER NOT NULL DEFAULT 0,
    triggered_by TEXT NOT NULL DEFAULT 'manual' CHECK (triggered_by IN ('manual', 'scheduler')),
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

-- Bảng nhật ký thao tác hệ thống (Audit Log)
CREATE TABLE IF NOT EXISTS audit_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    username TEXT NOT NULL,
    action TEXT NOT NULL,
    target TEXT NOT NULL DEFAULT '',
    detail TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

-- Bổ sung cài đặt mặc định V2
INSERT OR IGNORE INTO settings (key, value) VALUES
    ('history_page_limit', '15'),
    ('auto_backup_device_enabled', 'false'),
    ('auto_backup_device_time', '23:00'),
    ('auto_backup_keep_count', '10');
