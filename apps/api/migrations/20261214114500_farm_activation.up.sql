-- A reset creates a new immutable issue. Never reset a consumed PIN in place.
CREATE TABLE farm_login_activations (
    issue_id uuid PRIMARY KEY REFERENCES farm_login_issues(id) ON DELETE CASCADE,
    used_at timestamptz NOT NULL DEFAULT now()
);
