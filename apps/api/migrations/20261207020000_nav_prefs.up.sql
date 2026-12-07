-- Office sidebar: one user's pinned pages (max 3) and recent pages (max 8, newest first) per
-- workspace. Hrefs are checked at the API boundary (`^/[a-z0-9/_-]{0,80}$`).
CREATE TABLE user_nav_prefs (
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    user_id      uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    pins         text[]      NOT NULL DEFAULT '{}' CHECK (cardinality(pins) <= 3),
    recent       text[]      NOT NULL DEFAULT '{}' CHECK (cardinality(recent) <= 8),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (workspace_id, user_id)
);
-- FK cascade from users.
CREATE INDEX user_nav_prefs_user ON user_nav_prefs (user_id);
