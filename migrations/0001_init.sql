-- Bảng người dùng đăng nhập phần mềm
CREATE TABLE IF NOT EXISTS users (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    full_name TEXT NOT NULL DEFAULT '',
    role TEXT NOT NULL DEFAULT 'user' CHECK (role IN ('admin', 'user')),
    is_active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

-- Bảng cấu hình hệ thống
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

INSERT OR IGNORE INTO settings (key, value) VALUES
    ('split_time', '12:00'),
    ('company_name', 'Công ty của bạn'),
    ('auto_sync_enabled', 'false'),
    ('auto_sync_mode', 'interval'),
    ('auto_sync_interval_minutes', '30'),
    ('auto_sync_fixed_times', '08:30,12:30,17:45'),
    ('device_idle_timeout_minutes', '5');

-- Bảng máy chấm công (hỗ trợ IP hoặc Domain)
CREATE TABLE IF NOT EXISTS devices (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    host TEXT NOT NULL,
    port INTEGER NOT NULL DEFAULT 4370,
    comm_key INTEGER NOT NULL DEFAULT 0,
    driver_type TEXT NOT NULL DEFAULT 'zkteco' CHECK (driver_type IN ('zkteco', 'hikvision', 'dahua', 'mock')),
    is_active INTEGER NOT NULL DEFAULT 1,
    last_sync_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

-- Bảng nhân viên
CREATE TABLE IF NOT EXISTS employees (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    emp_code TEXT NOT NULL UNIQUE,
    full_name TEXT NOT NULL,
    department TEXT NOT NULL DEFAULT '',
    position TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'inactive')),
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

-- Bảng dữ liệu công (chống trùng lặp theo emp_code + punch_time)
CREATE TABLE IF NOT EXISTS attendance_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    emp_code TEXT NOT NULL,
    device_id INTEGER REFERENCES devices(id) ON DELETE SET NULL,
    punch_time TEXT NOT NULL,
    verify_mode TEXT NOT NULL DEFAULT '',
    is_manual INTEGER NOT NULL DEFAULT 0,
    note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
    UNIQUE(emp_code, punch_time)
);

CREATE INDEX IF NOT EXISTS idx_attendance_logs_punch_time ON attendance_logs(punch_time);
CREATE INDEX IF NOT EXISTS idx_attendance_logs_emp_code ON attendance_logs(emp_code);

-- Bảng lịch sử đồng bộ
CREATE TABLE IF NOT EXISTS sync_histories (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    device_id INTEGER REFERENCES devices(id) ON DELETE CASCADE,
    sync_type TEXT NOT NULL CHECK (sync_type IN ('employees', 'logs')),
    triggered_by TEXT NOT NULL DEFAULT 'manual' CHECK (triggered_by IN ('manual', 'scheduler')),
    status TEXT NOT NULL CHECK (status IN ('success', 'error')),
    records_fetched INTEGER NOT NULL DEFAULT 0,
    records_inserted INTEGER NOT NULL DEFAULT 0,
    message TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);
