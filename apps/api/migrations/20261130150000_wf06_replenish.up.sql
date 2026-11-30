-- WF-06 low-stock replenishment proposals (contracts §11.10, §11.20 Q1): one proposal per open
-- Odoo orderpoint need; approval, then one `action_replenish` execution.

-- List keeps wf04_stock (20261130130000) so the merged tip loses nothing.
ALTER TABLE integration_pairs DROP CONSTRAINT integration_pairs_workflow_key_check,
    ADD CONSTRAINT integration_pairs_workflow_key_check CHECK (workflow_key IN
        ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock', 'wf06_replenish'));
ALTER TABLE approval_policies DROP CONSTRAINT approval_policies_workflow_key_check,
    ADD CONSTRAINT approval_policies_workflow_key_check CHECK (workflow_key IN
        ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock', 'wf06_replenish'));
ALTER TABLE approval_requests DROP CONSTRAINT approval_requests_workflow_key_check,
    ADD CONSTRAINT approval_requests_workflow_key_check CHECK (workflow_key IN
        ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock', 'wf06_replenish'));
ALTER TABLE workflow_executions DROP CONSTRAINT workflow_executions_workflow_key_check,
    ADD CONSTRAINT workflow_executions_workflow_key_check CHECK (workflow_key IN
        ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock', 'wf06_replenish'));
ALTER TABLE exchange_expectations DROP CONSTRAINT exchange_expectations_workflow_key_check,
    ADD CONSTRAINT exchange_expectations_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf06_replenish'));

CREATE TABLE replenish_proposals (
    id                       uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id             uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    pair_id                  uuid        NOT NULL,
    orderpoint_ref           text        NOT NULL CHECK (char_length(orderpoint_ref) BETWEEN 1 AND 300),
    product_ref              text        NOT NULL CHECK (char_length(product_ref) BETWEEN 1 AND 300),
    location_ref             text        NOT NULL CHECK (char_length(location_ref) BETWEEN 1 AND 300),
    supplier_ref             text        CHECK (char_length(supplier_ref) BETWEEN 1 AND 300),
    qty                      numeric     NOT NULL CHECK (qty > 0),
    uom_ref                  text        NOT NULL CHECK (char_length(uom_ref) BETWEEN 1 AND 300),
    unit_price               numeric,
    currency_ref             text        CHECK (char_length(currency_ref) BETWEEN 1 AND 64),
    est_cost                 numeric,
    rationale                jsonb       NOT NULL CHECK (jsonb_typeof(rationale) = 'object'
        AND octet_length(rationale::text) <= 16384),
    status                   text        NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'blocked',
        'pending_approval', 'approved', 'rejected', 'executing', 'done', 'superseded', 'failed')),
    blocked_reasons          text[]      NOT NULL DEFAULT '{}' CHECK (blocked_reasons <@ ARRAY[
        'missing_supplier', 'rfq_linked_to_netsuite_po', 'netsuite_on_order_unacknowledged',
        'unmapped']::text[]),
    on_order_acknowledged_by uuid        REFERENCES users (id),
    approval_request_id      uuid,
    execution_id             uuid,
    result_rfq_ref           text        CHECK (char_length(result_rfq_ref) BETWEEN 1 AND 300),
    created_at               timestamptz NOT NULL DEFAULT now(),
    updated_at               timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT replenish_proposals_workspace_id_id_key UNIQUE (workspace_id, id),
    CHECK ((status = 'blocked') = (cardinality(blocked_reasons) > 0)),
    CHECK (status <> 'done' OR result_rfq_ref IS NOT NULL),
    FOREIGN KEY (workspace_id, pair_id) REFERENCES integration_pairs (workspace_id, id),
    FOREIGN KEY (workspace_id, approval_request_id) REFERENCES approval_requests (workspace_id, id),
    FOREIGN KEY (workspace_id, execution_id) REFERENCES workflow_executions (workspace_id, id)
);
CREATE UNIQUE INDEX replenish_proposals_one_open ON replenish_proposals (workspace_id, pair_id, orderpoint_ref)
    WHERE status IN ('draft', 'blocked', 'pending_approval', 'approved', 'executing');
CREATE INDEX replenish_proposals_list_idx ON replenish_proposals (workspace_id, pair_id, status, updated_at DESC);
CREATE UNIQUE INDEX replenish_proposals_request_key ON replenish_proposals (workspace_id, approval_request_id)
    WHERE approval_request_id IS NOT NULL;
