-- Create the users table and trigger for updated_at
BEGIN;

    CREATE TABLE users (
        id UUID NOT NULL DEFAULT gen_random_uuid(),
        email VARCHAR(254) NOT NULL UNIQUE,
        username VARCHAR(150) NOT NULL UNIQUE,
        full_name VARCHAR(255),
        password_hash VARCHAR(128) NOT NULL,
        is_admin BOOLEAN NOT NULL DEFAULT FALSE,
        is_superuser BOOLEAN NOT NULL DEFAULT FALSE,
        is_active BOOLEAN NOT NULL DEFAULT FALSE,
        is_email_confirmed BOOLEAN NOT NULL DEFAULT FALSE,
        properties JSONB NOT NULL DEFAULT '{}'::JSONB,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        PRIMARY KEY (id)
    );

    CREATE OR REPLACE FUNCTION trigger_set_timestamp()
    RETURNS TRIGGER AS $$
    BEGIN
      NEW.updated_at = NOW();
      RETURN NEW;
    END;
    $$ LANGUAGE plpgsql;

    CREATE TRIGGER set_timestamp
    BEFORE UPDATE ON users
    FOR EACH ROW
    EXECUTE PROCEDURE trigger_set_timestamp();

COMMIT;
