-- WF-02 PO, receipt and bill matching (contracts §11.3 X3, §11.6): review cases, tolerances, match runs.

ALTER TABLE integration_pairs DROP CONSTRAINT integration_pairs_workflow_key_check,
    ADD CONSTRAINT integration_pairs_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match'));
ALTER TABLE approval_policies DROP CONSTRAINT approval_policies_workflow_key_check,
    ADD CONSTRAINT approval_policies_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match'));
ALTER TABLE approval_requests DROP CONSTRAINT approval_requests_workflow_key_check,
    ADD CONSTRAINT approval_requests_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match'));
ALTER TABLE workflow_executions DROP CONSTRAINT workflow_executions_workflow_key_check,
    ADD CONSTRAINT workflow_executions_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match'));

-- X3: one thing a person must look at. At most one open case per subject and reason.
CREATE TABLE review_cases (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    workflow_key text        NOT NULL CHECK (workflow_key IN ('wf02_match')),
    pair_id      uuid        NOT NULL,
    subject_ref  text        NOT NULL CHECK (char_length(subject_ref) BETWEEN 1 AND 300),
    reason       text        NOT NULL CHECK (reason IN ('over_billed', 'over_received', 'price_variance',
        'uom_differs', 'currency_mismatch', 'unmapped_product', 'stale_snapshot', 'stock_discrepancy')),
    status       text        NOT NULL DEFAULT 'open' CHECK (status IN
        ('open', 'awaiting_correction', 'accepted', 'resolved_verified', 'superseded')),
    read_run_id  uuid        NOT NULL,
    evidence     jsonb       NOT NULL CHECK (jsonb_typeof(evidence) = 'object'
        AND octet_length(evidence::text) <= 65536),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT review_cases_workspace_id_id_key UNIQUE (workspace_id, id),
    FOREIGN KEY (workspace_id, pair_id) REFERENCES integration_pairs (workspace_id, id),
    FOREIGN KEY (workspace_id, read_run_id) REFERENCES ext_read_runs (workspace_id, id)
);
CREATE UNIQUE INDEX review_cases_one_open ON review_cases (workspace_id, workflow_key, subject_ref, reason)
    WHERE status IN ('open', 'awaiting_correction');
CREATE INDEX review_cases_list_idx ON review_cases (workspace_id, workflow_key, status, updated_at DESC);

-- Append-only log of every case move (people and the matcher).
CREATE TABLE review_case_decisions (
    id            uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id  uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    case_id       uuid        NOT NULL,
    decision      text        NOT NULL CHECK (decision IN
        ('accept', 'request_correction', 'resolve_verified', 'supersede')),
    actor_kind    text        NOT NULL CHECK (actor_kind IN ('user', 'system')),
    actor_user_id uuid        REFERENCES users (id),
    reason        text        CHECK (char_length(reason) BETWEEN 1 AND 2000),
    snapshot_seen uuid,
    created_at    timestamptz NOT NULL DEFAULT clock_timestamp(),
    CHECK ((actor_kind = 'user') = (decision IN ('accept', 'request_correction'))),
    CHECK ((actor_kind = 'user') = (actor_user_id IS NOT NULL)),
    CHECK (actor_kind = 'system' OR reason IS NOT NULL),
    CHECK (actor_kind = 'system' OR snapshot_seen IS NOT NULL),
    FOREIGN KEY (workspace_id, case_id) REFERENCES review_cases (workspace_id, id) ON DELETE CASCADE
);
CREATE INDEX review_case_decisions_case_idx ON review_case_decisions (workspace_id, case_id, created_at);
CREATE TRIGGER review_case_decisions_fixed BEFORE UPDATE OR DELETE ON review_case_decisions
    FOR EACH ROW EXECUTE FUNCTION workflow_append_only();

-- Per pair and currency. No row = exact (D-24).
CREATE TABLE match_tolerances (
    id               uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id     uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    pair_id          uuid        NOT NULL,
    currency_ref     text        NOT NULL CHECK (char_length(currency_ref) BETWEEN 1 AND 64),
    qty_pct          numeric     NOT NULL DEFAULT 0 CHECK (qty_pct >= 0),
    qty_abs          numeric     NOT NULL DEFAULT 0 CHECK (qty_abs >= 0),
    amount_pct       numeric     NOT NULL DEFAULT 0 CHECK (amount_pct >= 0),
    amount_abs_minor bigint      NOT NULL DEFAULT 0 CHECK (amount_abs_minor >= 0),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT match_tolerances_workspace_id_id_key UNIQUE (workspace_id, id),
    UNIQUE (workspace_id, pair_id, currency_ref),
    FOREIGN KEY (workspace_id, pair_id) REFERENCES integration_pairs (workspace_id, id) ON DELETE CASCADE
);

-- One comparison of one PO. Same inputs -> same hash -> no second run.
CREATE TABLE match_runs (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    pair_id      uuid        NOT NULL,
    po_ref       text        NOT NULL CHECK (char_length(po_ref) BETWEEN 1 AND 300),
    read_run_id  uuid,
    inputs_hash  text        NOT NULL CHECK (inputs_hash ~ '^[0-9a-f]{64}$'),
    status       text        NOT NULL DEFAULT 'running' CHECK (status IN ('running', 'done', 'failed')),
    error_class  text        CHECK (error_class IN ('transient', 'ambiguous', 'auth',
        'permission', 'not_found', 'validation', 'conflict', 'unknown')),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT match_runs_workspace_id_id_key UNIQUE (workspace_id, id),
    UNIQUE (workspace_id, pair_id, po_ref, inputs_hash),
    CHECK ((status = 'failed') = (error_class IS NOT NULL)),
    FOREIGN KEY (workspace_id, pair_id) REFERENCES integration_pairs (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, read_run_id) REFERENCES ext_read_runs (workspace_id, id)
);
CREATE INDEX match_runs_latest_idx ON match_runs (workspace_id, pair_id, po_ref, created_at DESC);

-- One PO line's result in a run. Filled by one INSERT ... SELECT; never updated.
CREATE TABLE match_lines (
    id             uuid    PRIMARY KEY DEFAULT uuidv7(),
    workspace_id   uuid    NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    run_id         uuid    NOT NULL,
    po_line_ref    text    NOT NULL CHECK (char_length(po_line_ref) BETWEEN 1 AND 300),
    ordered_qty    numeric NOT NULL,
    received_qty   numeric NOT NULL,
    billed_qty     numeric NOT NULL,
    ordered_amount numeric,
    billed_amount  numeric,
    currency_ref   text    NOT NULL CHECK (char_length(currency_ref) BETWEEN 1 AND 64),
    control        text    NOT NULL CHECK (control IN ('ordered', 'received')),
    result         text    NOT NULL CHECK (result IN ('matched', 'within_tolerance', 'awaiting_receipt',
        'awaiting_bill', 'mismatch', 'unverifiable')),
    reasons        text[]  NOT NULL DEFAULT '{}' CHECK (reasons <@ ARRAY['over_billed', 'over_received',
        'price_variance', 'uom_differs', 'currency_mismatch', 'unmapped_product', 'stale_snapshot',
        'stock_discrepancy']::text[]),
    draft_billed   boolean NOT NULL DEFAULT false,
    record_ids     uuid[]  NOT NULL DEFAULT '{}',
    UNIQUE (run_id, po_line_ref),
    CHECK ((result IN ('mismatch', 'unverifiable')) = (cardinality(reasons) > 0)),
    FOREIGN KEY (workspace_id, run_id) REFERENCES match_runs (workspace_id, id) ON DELETE CASCADE
);
