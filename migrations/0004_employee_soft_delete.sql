-- Hỗ trợ đưa nhân viên vào danh sách đã xóa (Soft Delete) & khôi phục
ALTER TABLE employees ADD COLUMN is_deleted INTEGER NOT NULL DEFAULT 0;
ALTER TABLE employees ADD COLUMN deleted_at TEXT;
