CREATE TABLE IF NOT EXISTS lahak_groups (
    id UUID NOT NULL DEFAULT gen_random_uuid(),
    name TEXT NOT NULL UNIQUE,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS lahak_permissions (
    id UUID NOT NULL DEFAULT gen_random_uuid(),
    name TEXT NOT NULL UNIQUE,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS lahak_users_groups (
    user_id UUID REFERENCES lahak_users(id),
    group_id UUID REFERENCES lahak_groups(id),
    PRIMARY KEY (user_id, group_id)
);

CREATE TABLE IF NOT EXISTS lahak_user_permissions (
    user_id UUID REFERENCES lahak_users(id),
    permission_id UUID REFERENCES lahak_permissions(id),
    PRIMARY KEY (user_id, permission_id)
);

CREATE TABLE IF NOT EXISTS lahak_groups_permissions (
    group_id UUID REFERENCES lahak_groups(id),
    permission_id UUID REFERENCES lahak_permissions(id),
    PRIMARY KEY (group_id, permission_id)
);
