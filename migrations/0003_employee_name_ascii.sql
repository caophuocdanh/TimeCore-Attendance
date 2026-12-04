-- Bổ sung trường tên nhân viên không dấu để đồng bộ lên máy chấm công
ALTER TABLE employees ADD COLUMN full_name_ascii TEXT NOT NULL DEFAULT '';
