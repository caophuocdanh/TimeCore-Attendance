-- Hỗ trợ ZKTeco ADMS (HTTP Push Protocol)
ALTER TABLE devices ADD COLUMN serial_number TEXT NOT NULL DEFAULT '';
ALTER TABLE devices ADD COLUMN connection_mode TEXT NOT NULL DEFAULT 'pull' CHECK (connection_mode IN ('pull', 'adms', 'both'));
ALTER TABLE devices ADD COLUMN last_heartbeat_at TEXT;
ALTER TABLE devices ADD COLUMN adms_push_version TEXT NOT NULL DEFAULT '';

CREATE UNIQUE INDEX IF NOT EXISTS idx_devices_serial_number
    ON devices(serial_number) WHERE serial_number != '';

CREATE TABLE IF NOT EXISTS adms_commands (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    device_id INTEGER NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
    serial_number TEXT NOT NULL,
    command_text TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'sent', 'ack', 'error')),
    return_code INTEGER,
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
    ack_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_adms_commands_pending
    ON adms_commands(serial_number, status, id);

INSERT OR IGNORE INTO settings (key, value) VALUES
    ('adms_auto_register', 'false');
