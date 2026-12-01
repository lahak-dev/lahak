ALTER TABLE lahak_users ALTER COLUMN is_active SET DEFAULT FALSE;

ALTER TABLE lahak_users
    DROP COLUMN IF EXISTS last_login,
    DROP COLUMN IF EXISTS last_name,
    DROP COLUMN IF EXISTS first_name;
