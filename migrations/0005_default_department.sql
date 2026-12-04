ALTER TABLE departments ADD COLUMN is_default INTEGER NOT NULL DEFAULT 0;

INSERT OR IGNORE INTO departments (name, description, is_default)
VALUES ('Mặc định', 'Phòng ban mặc định cho nhân viên chưa phân bổ', 1);

UPDATE departments
SET is_default = 1
WHERE name = 'Mặc định';

UPDATE employees
SET department_id = (SELECT id FROM departments WHERE is_default = 1 ORDER BY id LIMIT 1)
WHERE department_id IS NULL
   OR department_id NOT IN (SELECT id FROM departments);
