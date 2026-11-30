-- WF-04 cross-system stock discrepancy monitoring (contracts §11.8): location scopes, checks, lines.

ALTER TABLE integration_pairs DROP CONSTRAINT integration_pairs_workflow_key_check,
    ADD CONSTRAINT integration_pairs_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock'));
ALTER TABLE approval_policies DROP CONSTRAINT approval_policies_workflow_key_check,
    ADD CONSTRAINT approval_policies_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock'));
ALTER TABLE approval_requests DROP CONSTRAINT approval_requests_workflow_key_check,
    ADD CONSTRAINT approval_requests_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock'));
ALTER TABLE workflow_executions DROP CONSTRAINT workflow_executions_workflow_key_check,
    ADD CONSTRAINT workflow_executions_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock'));
ALTER TABLE review_cases DROP CONSTRAINT review_cases_workflow_key_check,
    ADD CONSTRAINT review_cases_workflow_key_check CHECK (workflow_key IN ('wf02_match', 'wf04_stock'));
ALTER TABLE integration_mappings DROP CONSTRAINT integration_mappings_entity_check,
    ADD CONSTRAINT integration_mappings_entity_check CHECK (entity IN (
        'company', 'vendor', 'product', 'uom', 'currency', 'user', 'location', 'stock_location'));

-- The explicit location mapping: these Odoo locations together = this NetSuite location (D-42).
CREATE TABLE stock_location_scopes (
    id                   uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id         uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    pair_id              uuid        NOT NULL,
    odoo_location_ids    text[]      NOT NULL CHECK (cardinality(odoo_location_ids) >= 1),
    netsuite_location_id text        NOT NULL CHECK (char_length(netsuite_location_id) BETWEEN 1 AND 100),
    expected_equal       boolean     NOT NULL DEFAULT false,
    label                text        NOT NULL CHECK (char_length(label) BETWEEN 1 AND 100),
    created_at           timestamptz NOT NULL DEFAULT now(),
    updated_at           timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT stock_location_scopes_workspace_id_id_key UNIQUE (workspace_id, id),
    UNIQUE (workspace_id, pair_id, netsuite_location_id),
    FOREIGN KEY (workspace_id, pair_id) REFERENCES integration_pairs (workspace_id, id) ON DELETE CASCADE
);

-- One comparison of on-hand stock for a pair (D-41: on_hand only).
CREATE TABLE stock_checks (
    id                   uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id         uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    pair_id              uuid        NOT NULL,
    odoo_read_run_id     uuid,
    netsuite_read_run_id uuid,
    definition           text        NOT NULL DEFAULT 'on_hand' CHECK (definition IN ('on_hand')),
    freshness_minutes    integer     NOT NULL CHECK (freshness_minutes BETWEEN 1 AND 1440),
    status               text        NOT NULL DEFAULT 'running' CHECK (status IN ('running', 'done', 'failed')),
    error_class          text        CHECK (error_class IN ('transient', 'ambiguous', 'auth',
        'permission', 'not_found', 'validation', 'conflict', 'unknown')),
    created_at           timestamptz NOT NULL DEFAULT now(),
    updated_at           timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT stock_checks_workspace_id_id_key UNIQUE (workspace_id, id),
    CHECK ((status = 'failed') = (error_class IS NOT NULL)),
    FOREIGN KEY (workspace_id, pair_id) REFERENCES integration_pairs (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, odoo_read_run_id) REFERENCES ext_read_runs (workspace_id, id),
    FOREIGN KEY (workspace_id, netsuite_read_run_id) REFERENCES ext_read_runs (workspace_id, id)
);
CREATE INDEX stock_checks_pair_idx ON stock_checks (workspace_id, pair_id, created_at DESC);

-- One item x scope result. Filled by one INSERT ... SELECT; never updated.
CREATE TABLE stock_check_lines (
    id                  uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id        uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    check_id            uuid        NOT NULL,
    item_map_id         uuid        NOT NULL,
    scope_id            uuid        NOT NULL,
    odoo_qty            numeric,
    netsuite_qty        numeric,
    diff                numeric,
    odoo_fetched_at     timestamptz,
    netsuite_fetched_at timestamptz,
    result              text        NOT NULL CHECK (result IN ('equal', 'within_threshold', 'discrepancy',
        'stale', 'unit_unmapped', 'not_expected_equal')),
    reasons             text[]      NOT NULL DEFAULT '{}'
        CHECK (reasons <@ ARRAY['item_not_found', 'permission_denied']::text[]),
    record_ids          uuid[]      NOT NULL DEFAULT '{}',
    UNIQUE (check_id, item_map_id, scope_id),
    FOREIGN KEY (workspace_id, check_id) REFERENCES stock_checks (workspace_id, id) ON DELETE CASCADE,
    -- Q3: a removed product mapping takes its history lines; its case is superseded by the next check
    FOREIGN KEY (workspace_id, item_map_id) REFERENCES integration_mappings (workspace_id, id) ON DELETE CASCADE,
    -- scope with history cannot be removed (409 scope_in_use)
    FOREIGN KEY (workspace_id, scope_id) REFERENCES stock_location_scopes (workspace_id, id)
);
CREATE INDEX stock_check_lines_scope_idx ON stock_check_lines (workspace_id, scope_id);
CREATE INDEX stock_check_lines_map_idx ON stock_check_lines (workspace_id, item_map_id);
-- Check line -> latest case of its subject.
CREATE INDEX review_cases_subject_idx ON review_cases (workspace_id, workflow_key, subject_ref, created_at DESC);
