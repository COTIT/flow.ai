-- WF-22 customer return when sale and stock sit apart (contracts §16.2, §16.10): one proposal =
-- a return receipt in the stock entity's ERP + a credit note in the selling entity's ERP; one
-- approval, two executions (Y6), the credit only after the receipt is verified (D-W20). Lists
-- owned by sibling migrations are widened by OR-ing our values (WF-08 technique); the down
-- migration cuts only its own OR term. Needs WF-09 (group entities), WF-15 (Y6).

CREATE FUNCTION wf22_return_widen(tbl text, con text, extra text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I CHECK ((%s) OR (%s))',
        tbl, con, con, substring(prev FROM '^CHECK \((.*)\)$'), extra);
END
$$;

SELECT wf22_return_widen('ext_records', 'ext_records_kind_check', 'kind = ''return_doc''');
SELECT wf22_return_widen('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf22_return''');
SELECT wf22_return_widen(t, t || '_workflow_key_check', 'workflow_key = ''wf22_return''')
FROM unnest(ARRAY['approval_requests', 'workflow_executions', 'exchange_expectations']) t;
-- A return request has no pair (two group entities, §16.9).
SELECT wf22_return_widen('approval_requests', 'approval_requests_pair_required', 'workflow_key = ''wf22_return''');
DROP FUNCTION wf22_return_widen(text, text, text);

-- One return of goods from one customer invoice. Quantities and the credit total are numeric,
-- computed in SQL from the invoice lines as read (`source_read_run_id`).
CREATE TABLE return_proposals (
    id                   uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id         uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    sale_entity_id       uuid        NOT NULL,
    stock_entity_id      uuid        NOT NULL,
    invoice_ext_id       text        NOT NULL CHECK (char_length(invoice_ext_id) BETWEEN 1 AND 100),
    invoice_label        text        NOT NULL CHECK (char_length(invoice_label) BETWEEN 1 AND 200),
    -- The invoice's customer in the selling ERP; the selling entity as a partner in the stock ERP.
    customer_ext_id      text        NOT NULL CHECK (char_length(customer_ext_id) BETWEEN 1 AND 100),
    stock_partner_ext_id text        CHECK (char_length(stock_partner_ext_id) BETWEEN 1 AND 100),
    source_read_run_id   uuid        NOT NULL,
    -- [{invoice_line_ext_id, item: {source_id, target_id, label}, uom, qty, invoiced_qty,
    --   price_unit, amount}], decimal strings; target_id NULL only while blocked.
    lines                jsonb       NOT NULL
        CHECK (jsonb_typeof(lines) = 'array' AND octet_length(lines::text) <= 262144),
    currency_ref         text        NOT NULL CHECK (char_length(currency_ref) BETWEEN 1 AND 64),
    currency_decimals    smallint    NOT NULL CHECK (currency_decimals BETWEEN 0 AND 6),
    amount               numeric     NOT NULL CHECK (amount >= 0),
    status               text        NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'blocked',
        'pending_approval', 'approved', 'executing', 'done', 'partially_done', 'failed', 'rejected',
        'superseded')),
    blocked_reasons      text[]      NOT NULL DEFAULT '{}',
    requested_by         uuid        NOT NULL REFERENCES users (id),
    approval_request_id  uuid,
    created_at           timestamptz NOT NULL DEFAULT now(),
    updated_at           timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT return_proposals_workspace_id_id_key UNIQUE (workspace_id, id),
    CHECK (sale_entity_id <> stock_entity_id),
    -- Reasons stay on a superseded row as history.
    CHECK (status = 'superseded' OR (status = 'blocked') = (cardinality(blocked_reasons) > 0)),
    FOREIGN KEY (workspace_id, sale_entity_id) REFERENCES group_entities (workspace_id, id),
    FOREIGN KEY (workspace_id, stock_entity_id) REFERENCES group_entities (workspace_id, id),
    FOREIGN KEY (workspace_id, source_read_run_id) REFERENCES ext_read_runs (workspace_id, id),
    FOREIGN KEY (workspace_id, approval_request_id) REFERENCES approval_requests (workspace_id, id)
);
-- One open return per invoice at a time.
CREATE UNIQUE INDEX return_proposals_one_open ON return_proposals (workspace_id, sale_entity_id, invoice_ext_id)
    WHERE status IN ('draft', 'blocked', 'pending_approval', 'approved', 'executing');
CREATE INDEX return_proposals_list_idx ON return_proposals (workspace_id, status, id DESC);
CREATE INDEX return_proposals_stock_entity_idx ON return_proposals (workspace_id, stock_entity_id);
CREATE INDEX return_proposals_run_idx ON return_proposals (workspace_id, source_read_run_id);
CREATE UNIQUE INDEX return_proposals_request_idx ON return_proposals (workspace_id, approval_request_id)
    WHERE approval_request_id IS NOT NULL;

-- The two writes of a proposal. `credit_note` stays `waiting` until the receipt is verified; a
-- failed receipt makes it `skipped` (no credit without goods).
CREATE TABLE return_proposal_steps (
    id            uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id  uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    proposal_id   uuid        NOT NULL,
    step          text        NOT NULL CHECK (step IN ('return_receipt', 'credit_note')),
    entity_id     uuid        NOT NULL,
    status        text        NOT NULL
        CHECK (status IN ('waiting', 'pending', 'executing', 'done', 'linked', 'failed', 'skipped')),
    execution_id  uuid,
    result_ext_id text        CHECK (char_length(result_ext_id) BETWEEN 1 AND 100),
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT return_proposal_steps_workspace_id_id_key UNIQUE (workspace_id, id),
    CONSTRAINT return_proposal_steps_one_per_step UNIQUE (proposal_id, step),
    FOREIGN KEY (workspace_id, proposal_id) REFERENCES return_proposals (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, entity_id) REFERENCES group_entities (workspace_id, id),
    FOREIGN KEY (workspace_id, execution_id) REFERENCES workflow_executions (workspace_id, id),
    CHECK (status NOT IN ('done', 'linked') OR result_ext_id IS NOT NULL),
    -- A step never runs, finishes or fails without its own execution.
    CHECK (status NOT IN ('executing', 'done', 'linked', 'failed') OR execution_id IS NOT NULL)
);
CREATE INDEX return_proposal_steps_entity_idx ON return_proposal_steps (workspace_id, entity_id);
CREATE UNIQUE INDEX return_proposal_steps_execution_idx ON return_proposal_steps (workspace_id, execution_id)
    WHERE execution_id IS NOT NULL;
