ALTER TABLE lahak_users_groups
    DROP CONSTRAINT IF EXISTS lahak_users_groups_user_id_fkey,
    ADD CONSTRAINT lahak_users_groups_user_id_fkey
        FOREIGN KEY (user_id) REFERENCES lahak_users(id) ON DELETE CASCADE;

ALTER TABLE lahak_user_permissions
    DROP CONSTRAINT IF EXISTS lahak_user_permissions_user_id_fkey,
    ADD CONSTRAINT lahak_user_permissions_user_id_fkey
        FOREIGN KEY (user_id) REFERENCES lahak_users(id) ON DELETE CASCADE;
