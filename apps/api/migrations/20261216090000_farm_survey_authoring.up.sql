ALTER TABLE farm_surveys
    ADD COLUMN revision bigint NOT NULL DEFAULT 1 CHECK (revision > 0),
    ADD COLUMN deleted_at timestamptz,
    ADD CONSTRAINT farm_surveys_delete_drafts_only CHECK (deleted_at IS NULL OR status = 'draft');

-- No default incentive policy. Existing live surveys retain their promised rewards.
CREATE TABLE farm_survey_incentive_caps (
    workspace_id uuid NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    currency_id uuid NOT NULL,
    max_minor bigint NOT NULL CHECK (max_minor > 0),
    updated_by uuid NOT NULL REFERENCES users (id),
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (workspace_id, currency_id),
    FOREIGN KEY (workspace_id, currency_id) REFERENCES currencies (workspace_id, id)
);
