CREATE TABLE admin_log (
    id UUID NOT NULL DEFAULT gen_random_uuid(),
    action_time TIMESTAMPTZ NOT NULL DEFAULT now(),
    user_id UUID REFERENCES users(id) ON DELETE SET NULL,
    model_name TEXT NOT NULL,
    object_id TEXT,
    object_repr VARCHAR(200) NOT NULL,
    action_flag SMALLINT NOT NULL CHECK (action_flag IN (1, 2, 3)),
    change_message TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (id)
);

CREATE INDEX admin_log_user_recent_idx
    ON admin_log (user_id, action_time DESC);

CREATE INDEX admin_log_object_idx
    ON admin_log (model_name, object_id, action_time);
