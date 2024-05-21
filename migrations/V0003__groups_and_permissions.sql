CREATE TABLE IF NOT EXISTS groups (
    id UUID NOT NULL DEFAULT gen_random_uuid(),
    name TEXT NOT NULL UNIQUE,
    PRIMARY KEY (id)
);


-- Create `permissions` table.
CREATE TABLE IF NOT EXISTS permissions (
    id UUID NOT NULL DEFAULT gen_random_uuid(),
    name TEXT NOT NULL UNIQUE,
    PRIMARY KEY (id)
);


CREATE TABLE IF NOT EXISTS users_groups (
    user_id UUID REFERENCES users(id),
    group_id UUID REFERENCES groups(id),
    PRIMARY KEY (user_id, group_id)
);


-- Single user permissions 
CREATE TABLE IF NOT EXISTS user_permissions (
    user_id UUID REFERENCES users(id),
    permission_id UUID REFERENCES permissions(id),
    PRIMARY KEY (user_id, permission_id)
);


-- Group permissions (apply to multiple users)
CREATE TABLE IF NOT EXISTS groups_permissions (
    group_id UUID REFERENCES groups(id),
    permission_id UUID REFERENCES permissions(id),
    PRIMARY KEY (group_id, permission_id)
);
