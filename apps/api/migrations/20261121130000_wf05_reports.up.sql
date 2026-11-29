-- WF-05 cross-ERP reports (contracts §11.2, §11.9, §11.17) plus the shared read snapshot (X1, X2).

ALTER TABLE integration_pairs DROP CONSTRAINT integration_pairs_workflow_key_check,
    ADD CONSTRAINT integration_pairs_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report'));
ALTER TABLE approval_policies DROP CONSTRAINT approval_policies_workflow_key_check,
    ADD CONSTRAINT approval_policies_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report'));
ALTER TABLE approval_requests DROP CONSTRAINT approval_requests_workflow_key_check,
    ADD CONSTRAINT approval_requests_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report'));
ALTER TABLE workflow_executions DROP CONSTRAINT workflow_executions_workflow_key_check,
    ADD CONSTRAINT workflow_executions_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report'));

ALTER TABLE scheduled_reports DROP CONSTRAINT scheduled_reports_report_check,
    ADD CONSTRAINT scheduled_reports_report_check CHECK (report IN
        ('sales_summary', 'attention', 'overdue_invoices', 'stock', 'cross_erp_exceptions'));

-- One provider read: how far it got and why it stopped.
CREATE TABLE ext_read_runs (
    id             uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id   uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    connection_id  uuid        NOT NULL,
    purpose        text        NOT NULL CHECK (purpose IN
        ('wf02_match', 'wf04_stock', 'wf05_report', 'wf06_replenish', 'wf07_custom')),
    status         text        NOT NULL DEFAULT 'running'
        CHECK (status IN ('running', 'succeeded', 'partial', 'failed')),
    partial_reason text        CHECK (partial_reason IN ('row_ceiling', 'page_limit')),
    pages          integer     NOT NULL DEFAULT 0 CHECK (pages >= 0),
    rows           integer     NOT NULL DEFAULT 0 CHECK (rows >= 0),
    error_class    text        CHECK (error_class IN ('transient', 'ambiguous', 'auth',
        'permission', 'not_found', 'validation', 'conflict', 'unknown')),
    started_at     timestamptz NOT NULL DEFAULT now(),
    finished_at    timestamptz,
    CONSTRAINT ext_read_runs_workspace_id_id_key UNIQUE (workspace_id, id),
    CHECK ((status = 'partial') = (partial_reason IS NOT NULL)),
    CHECK ((status = 'failed') = (error_class IS NOT NULL)),
    CHECK ((status = 'running') = (finished_at IS NULL)),
    FOREIGN KEY (workspace_id, connection_id) REFERENCES integration_connections (workspace_id, id)
);
CREATE INDEX ext_read_runs_connection_idx ON ext_read_runs (workspace_id, connection_id, started_at DESC);

-- One fetched record or line, as read. Never updated.
CREATE TABLE ext_records (
    id                 uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id       uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    connection_id      uuid        NOT NULL,
    read_run_id        uuid        NOT NULL,
    kind               text        NOT NULL CHECK (kind IN ('purchase_order', 'purchase_order_line',
        'receipt', 'receipt_line', 'bill', 'bill_line', 'product_policy', 'stock_quant',
        'stock_location', 'stock_move_line', 'inventory_location', 'delivery', 'sales_order',
        'invoice', 'fulfillment', 'orderpoint', 'supplier_price')),
    ext_id             text        NOT NULL CHECK (char_length(ext_id) BETWEEN 1 AND 100),
    parent_ext_id      text        CHECK (char_length(parent_ext_id) BETWEEN 1 AND 100),
    item_ref           text        CHECK (char_length(item_ref) BETWEEN 1 AND 100),
    uom_ref            text        CHECK (char_length(uom_ref) BETWEEN 1 AND 100),
    location_ref       text        CHECK (char_length(location_ref) BETWEEN 1 AND 100),
    currency_ref       text        CHECK (char_length(currency_ref) BETWEEN 1 AND 100),
    qty                numeric,
    amount             numeric,
    doc_date           date,
    event_at           timestamptz,
    state              text        CHECK (char_length(state) BETWEEN 1 AND 64),
    source_modified_at timestamptz,
    fetched_at         timestamptz NOT NULL,
    raw                jsonb       NOT NULL
        CHECK (jsonb_typeof(raw) = 'object' AND octet_length(raw::text) <= 65536),
    CONSTRAINT ext_records_workspace_id_id_key UNIQUE (workspace_id, id),
    CONSTRAINT ext_records_key UNIQUE (workspace_id, connection_id, kind, ext_id, read_run_id),
    FOREIGN KEY (workspace_id, connection_id) REFERENCES integration_connections (workspace_id, id),
    FOREIGN KEY (workspace_id, read_run_id) REFERENCES ext_read_runs (workspace_id, id)
        ON DELETE CASCADE
);
CREATE INDEX ext_records_run_kind_idx ON ext_records (read_run_id, kind);

-- How a NetSuite sales order's externalId is built from the Odoo sale id (D-51).
CREATE TABLE report_join_rules (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    pair_id      uuid        NOT NULL,
    rule_key     text        NOT NULL CHECK (rule_key IN ('so_external_id_template')),
    template     text        NOT NULL CHECK (char_length(template) BETWEEN 1 AND 200
        AND template LIKE '%{source_id}%'),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT report_join_rules_workspace_id_id_key UNIQUE (workspace_id, id),
    CONSTRAINT report_join_rules_key UNIQUE (workspace_id, pair_id, rule_key),
    FOREIGN KEY (workspace_id, pair_id) REFERENCES integration_pairs (workspace_id, id)
);

CREATE TABLE report_definitions (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    pair_id      uuid        NOT NULL,
    template_key text        NOT NULL CHECK (template_key IN ('fulfilled_without_invoice', 'rfq_vs_po')),
    params       jsonb       NOT NULL
        CHECK (jsonb_typeof(params) = 'object' AND octet_length(params::text) <= 4096),
    saved        boolean     NOT NULL DEFAULT false,
    created_by   uuid        REFERENCES users (id),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT report_definitions_workspace_id_id_key UNIQUE (workspace_id, id),
    FOREIGN KEY (workspace_id, pair_id) REFERENCES integration_pairs (workspace_id, id)
);
CREATE INDEX report_definitions_saved_idx ON report_definitions (workspace_id, created_by)
    WHERE saved;

CREATE TABLE report_runs (
    id                   uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id         uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    definition_id        uuid,
    pair_id              uuid        NOT NULL,
    template_key         text        NOT NULL
        CHECK (template_key IN ('fulfilled_without_invoice', 'rfq_vs_po')),
    params               jsonb       NOT NULL
        CHECK (jsonb_typeof(params) = 'object' AND octet_length(params::text) <= 4096),
    tz                   text        NOT NULL CHECK (char_length(tz) BETWEEN 1 AND 64),
    date_from            date        NOT NULL,
    date_to              date        NOT NULL,
    status               text        NOT NULL DEFAULT 'queued'
        CHECK (status IN ('queued', 'running', 'succeeded', 'partial', 'failed')),
    odoo_read_run_id     uuid,
    netsuite_read_run_id uuid,
    as_of                timestamptz,
    created_at           timestamptz NOT NULL DEFAULT now(),
    updated_at           timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT report_runs_workspace_id_id_key UNIQUE (workspace_id, id),
    CHECK (date_from <= date_to),
    FOREIGN KEY (workspace_id, definition_id) REFERENCES report_definitions (workspace_id, id),
    FOREIGN KEY (workspace_id, pair_id) REFERENCES integration_pairs (workspace_id, id),
    FOREIGN KEY (workspace_id, odoo_read_run_id) REFERENCES ext_read_runs (workspace_id, id),
    FOREIGN KEY (workspace_id, netsuite_read_run_id) REFERENCES ext_read_runs (workspace_id, id)
);
CREATE INDEX report_runs_definition_idx ON report_runs (definition_id, created_at DESC)
    WHERE definition_id IS NOT NULL;

-- One left record and what it matched. Never updated; totals are summed at read time.
CREATE TABLE report_rows (
    id               uuid    PRIMARY KEY DEFAULT uuidv7(),
    workspace_id     uuid    NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    run_id           uuid    NOT NULL,
    left_record_id   uuid    NOT NULL,
    right_record_ids uuid[]  NOT NULL DEFAULT '{}',
    match_state      text    NOT NULL CHECK (match_state IN ('matched', 'unmatched', 'ambiguous')),
    currency_ref     text    CHECK (char_length(currency_ref) BETWEEN 1 AND 64),
    amount           numeric,
    CHECK ((match_state = 'unmatched') = (cardinality(right_record_ids) = 0)),
    -- §11.17 B1.2-A: a matched row may cite one sales order's several invoices.
    CHECK (match_state <> 'ambiguous' OR cardinality(right_record_ids) > 1),
    FOREIGN KEY (workspace_id, run_id) REFERENCES report_runs (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, left_record_id) REFERENCES ext_records (workspace_id, id)
);
CREATE INDEX report_rows_run_idx ON report_rows (run_id, match_state, id);
