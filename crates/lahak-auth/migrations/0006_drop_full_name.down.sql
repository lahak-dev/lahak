ALTER TABLE lahak_users ADD COLUMN full_name VARCHAR(255);

UPDATE lahak_users
SET full_name = NULLIF(btrim(first_name || ' ' || last_name), '');
