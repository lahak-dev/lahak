ALTER TABLE users_groups
    DROP CONSTRAINT IF EXISTS users_groups_user_id_fkey,
    ADD CONSTRAINT users_groups_user_id_fkey
        FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE;

ALTER TABLE user_permissions
    DROP CONSTRAINT IF EXISTS user_permissions_user_id_fkey,
    ADD CONSTRAINT user_permissions_user_id_fkey
        FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE;
