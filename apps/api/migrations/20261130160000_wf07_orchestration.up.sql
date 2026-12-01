-- WF-07 configurable order-to-fulfilment orchestration (contracts §11.11): versioned definitions,
-- runs pinned to a version, one row per run step.
-- Merge order: 20261130130000_wf04_stock → 20261130140000_zoho_provider → 20261130150000_wf06_replenish
-- → this. The CHECK lists below are the union including wf04_stock / wf06_replenish / stock_location.

ALTER TABLE integration_pairs DROP CONSTRAINT integration_pairs_workflow_key_check,
    ADD CONSTRAINT integration_pairs_workflow_key_check CHECK (workflow_key IN
        ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock', 'wf06_replenish', 'wf07_custom'));
ALTER TABLE approval_policies DROP CONSTRAINT approval_policies_workflow_key_check,
    ADD CONSTRAINT approval_policies_workflow_key_check CHECK (workflow_key IN
        ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock', 'wf06_replenish', 'wf07_custom'));
ALTER TABLE approval_requests DROP CONSTRAINT approval_requests_workflow_key_check,
    ADD CONSTRAINT approval_requests_workflow_key_check CHECK (workflow_key IN
        ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock', 'wf06_replenish', 'wf07_custom'));
ALTER TABLE workflow_executions DROP CONSTRAINT workflow_executions_workflow_key_check,
    ADD CONSTRAINT workflow_executions_workflow_key_check CHECK (workflow_key IN
        ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock', 'wf06_replenish', 'wf07_custom'));
ALTER TABLE exchange_expectations DROP CONSTRAINT exchange_expectations_workflow_key_check,
    ADD CONSTRAINT exchange_expectations_workflow_key_check CHECK (workflow_key IN
        ('wf01_purchase', 'wf06_replenish', 'wf07_custom'));
ALTER TABLE integration_mappings DROP CONSTRAINT integration_mappings_entity_check,
    ADD CONSTRAINT integration_mappings_entity_check CHECK (entity IN (
        'company', 'vendor', 'product', 'uom', 'currency', 'user', 'location', 'stock_location',
        'customer'));
ALTER TABLE workflow_incidents DROP CONSTRAINT workflow_incidents_kind_check,
    ADD CONSTRAINT workflow_incidents_kind_check CHECK (kind IN (
        'duplicate_obligation_risk', 'target_conflict', 'source_gone_after_execution',
        'connection_unhealthy', 'odoo_control_drift', 'source_changed_during_write',
        'source_changed_after_execution', 'tax_variance',
        'exchange_late', 'exchange_failed', 'auth_failure', 'permission_denied', 'rate_limited',
        'mapping_invalid', 'waiting_data'));

CREATE TABLE workflow_definitions (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    key          text        NOT NULL CHECK (key ~ '^[a-z][a-z0-9_]{0,63}$'),
    title        text        NOT NULL CHECK (char_length(title) BETWEEN 1 AND 200),
    status       text        NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'published', 'retired')),
    created_by   uuid        NOT NULL REFERENCES users (id),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT workflow_definitions_workspace_id_id_key UNIQUE (workspace_id, id),
    CONSTRAINT workflow_definitions_key UNIQUE (workspace_id, key)
);

CREATE TABLE workflow_definition_versions (
    id            uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id  uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    definition_id uuid        NOT NULL,
    version       integer     NOT NULL CHECK (version >= 1),
    spec          jsonb       NOT NULL
        CHECK (jsonb_typeof(spec) = 'object' AND octet_length(spec::text) <= 65536),
    spec_hash     text        NOT NULL CHECK (spec_hash ~ '^[0-9a-f]{64}$'),
    validation    jsonb       NOT NULL CHECK (jsonb_typeof(validation) = 'object'),
    created_by    uuid        NOT NULL REFERENCES users (id),
    published_by  uuid        REFERENCES users (id),
    published_at  timestamptz,
    created_at    timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT workflow_definition_versions_workspace_id_id_key UNIQUE (workspace_id, id),
    CONSTRAINT workflow_definition_versions_version_key UNIQUE (definition_id, version),
    FOREIGN KEY (workspace_id, definition_id) REFERENCES workflow_definitions (workspace_id, id),
    CHECK ((published_by IS NULL) = (published_at IS NULL)),
    -- D-74: four eyes on publish.
    CHECK (published_by IS NULL OR published_by <> created_by)
);

-- A published version never changes; no version is ever deleted (K5 style).
CREATE FUNCTION workflow_definition_versions_frozen() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' OR OLD.published_at IS NOT NULL THEN
        RAISE EXCEPTION 'published workflow versions cannot be changed' USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER workflow_definition_versions_frozen BEFORE UPDATE OR DELETE ON workflow_definition_versions
    FOR EACH ROW EXECUTE FUNCTION workflow_definition_versions_frozen();

CREATE TABLE workflow_runs (
    id             uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id   uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    version_id     uuid        NOT NULL,
    trigger_ref    text        NOT NULL CHECK (char_length(trigger_ref) BETWEEN 1 AND 300),
    correlation_id text        NOT NULL CHECK (correlation_id ~ '^vz-[0-9a-f]{32}$'),
    status         text        NOT NULL DEFAULT 'running' CHECK (status IN ('running', 'waiting_approval',
        'waiting_data', 'waiting_handoff', 'failed', 'succeeded', 'cancelled')),
    current_step   integer     NOT NULL DEFAULT 0 CHECK (current_step >= 0),
    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT workflow_runs_workspace_id_id_key UNIQUE (workspace_id, id),
    CONSTRAINT workflow_runs_correlation_key UNIQUE (workspace_id, correlation_id),
    FOREIGN KEY (workspace_id, version_id) REFERENCES workflow_definition_versions (workspace_id, id)
);
CREATE INDEX workflow_runs_list_idx ON workflow_runs (workspace_id, status, id DESC);
CREATE INDEX workflow_runs_version_idx ON workflow_runs (workspace_id, version_id);
CREATE INDEX workflow_runs_live_idx ON workflow_runs (updated_at)
    WHERE status NOT IN ('failed', 'succeeded', 'cancelled');

CREATE TABLE workflow_run_steps (
    id                  uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id        uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    run_id              uuid        NOT NULL,
    step_no             integer     NOT NULL CHECK (step_no >= 0),
    step_key            text        NOT NULL CHECK (char_length(step_key) BETWEEN 1 AND 64),
    capability_key      text        CHECK (char_length(capability_key) BETWEEN 1 AND 100),
    status              text        NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'running',
        'waiting', 'done', 'failed', 'skipped', 'handed_off')),
    input               jsonb       NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(input) = 'object'),
    output              jsonb       CHECK (jsonb_typeof(output) = 'object'),
    due_at              timestamptz,
    approval_request_id uuid,
    execution_id        uuid,
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT workflow_run_steps_workspace_id_id_key UNIQUE (workspace_id, id),
    CONSTRAINT workflow_run_steps_no_key UNIQUE (run_id, step_no),
    FOREIGN KEY (workspace_id, run_id) REFERENCES workflow_runs (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, approval_request_id) REFERENCES approval_requests (workspace_id, id),
    FOREIGN KEY (workspace_id, execution_id) REFERENCES workflow_executions (workspace_id, id)
);
CREATE INDEX workflow_run_steps_approval_idx ON workflow_run_steps (approval_request_id)
    WHERE approval_request_id IS NOT NULL;
CREATE INDEX workflow_run_steps_execution_idx ON workflow_run_steps (execution_id)
    WHERE execution_id IS NOT NULL;

-- Run events (`run_step`, `run_cancelled`) may have neither an execution nor a request.
ALTER TABLE workflow_events ADD COLUMN run_id uuid,
    ADD CONSTRAINT workflow_events_run_fk FOREIGN KEY (workspace_id, run_id)
        REFERENCES workflow_runs (workspace_id, id),
    DROP CONSTRAINT workflow_events_check,
    ADD CONSTRAINT workflow_events_anchor_check
        CHECK (execution_id IS NOT NULL OR approval_request_id IS NOT NULL OR run_id IS NOT NULL);
CREATE INDEX workflow_events_run_idx ON workflow_events (run_id, id) WHERE run_id IS NOT NULL;
