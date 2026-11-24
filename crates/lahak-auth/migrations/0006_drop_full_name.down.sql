ALTER TABLE users ADD COLUMN full_name VARCHAR(255);

UPDATE users
SET full_name = NULLIF(btrim(first_name || ' ' || last_name), '');
