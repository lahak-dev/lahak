ALTER TABLE users_groups
    DROP CONSTRAINT IF EXISTS users_groups_group_id_fkey,
    ADD CONSTRAINT users_groups_group_id_fkey
        FOREIGN KEY (group_id) REFERENCES groups(id) ON DELETE CASCADE;

ALTER TABLE groups_permissions
    DROP CONSTRAINT IF EXISTS groups_permissions_group_id_fkey,
    ADD CONSTRAINT groups_permissions_group_id_fkey
        FOREIGN KEY (group_id) REFERENCES groups(id) ON DELETE CASCADE;
