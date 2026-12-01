ALTER TABLE lahak_users_groups
    DROP CONSTRAINT IF EXISTS lahak_users_groups_group_id_fkey,
    ADD CONSTRAINT lahak_users_groups_group_id_fkey
        FOREIGN KEY (group_id) REFERENCES lahak_groups(id) ON DELETE CASCADE;

ALTER TABLE lahak_groups_permissions
    DROP CONSTRAINT IF EXISTS lahak_groups_permissions_group_id_fkey,
    ADD CONSTRAINT lahak_groups_permissions_group_id_fkey
        FOREIGN KEY (group_id) REFERENCES lahak_groups(id) ON DELETE CASCADE;
