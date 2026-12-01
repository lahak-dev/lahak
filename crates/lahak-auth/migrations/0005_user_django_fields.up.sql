ALTER TABLE lahak_users
    ADD COLUMN first_name VARCHAR(150) NOT NULL DEFAULT '',
    ADD COLUMN last_name VARCHAR(150) NOT NULL DEFAULT '',
    ADD COLUMN last_login TIMESTAMPTZ;

-- Backfill the split name from the legacy full_name column.
UPDATE lahak_users
SET first_name = COALESCE(split_part(full_name, ' ', 1), ''),
    last_name = CASE
        WHEN full_name IS NULL OR position(' ' IN full_name) = 0 THEN ''
        ELSE substring(full_name FROM position(' ' IN full_name) + 1)
    END
WHERE full_name IS NOT NULL;

-- Django treats newly created users as active by default.
ALTER TABLE lahak_users ALTER COLUMN is_active SET DEFAULT TRUE;
