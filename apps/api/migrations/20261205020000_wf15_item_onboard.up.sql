-- WF-15 new item onboarding into every ERP (contracts §16.2, §16.9, §16.10): Y6 one approval → N
-- executions on the shared approval / execution tables, item templates per entity, proposals and
-- one target row per entity. Lists owned by sibling migrations are widened by OR-ing our values
-- (WF-08 technique); the down migration cuts only our own OR term. Needs WF-09 (Y1), WF-11 (Y2).

CREATE FUNCTION wf15_item_onboard_widen(tbl text, con text, extra text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I CHECK ((%s) OR (%s))',
        tbl, con, con, substring(prev FROM '^CHECK \((.*)\)$'), extra);
END
$$;

SELECT wf15_item_onboard_widen('ext_records', 'ext_records_kind_check', 'kind = ''item''');
SELECT wf15_item_onboard_widen('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf15_item_onboard''');
SELECT wf15_item_onboard_widen(t, t || '_workflow_key_check', 'workflow_key = ''wf15_item_onboard''')
FROM unnest(ARRAY['approval_requests', 'workflow_executions', 'exchange_expectations']) t;
DROP FUNCTION wf15_item_onboard_widen(text, text, text);

-- Y6: a request without a pair (WF-15 targets are entities); one execution per target and step.
ALTER TABLE approval_requests ALTER COLUMN pair_id DROP NOT NULL,
    ADD CONSTRAINT approval_requests_pair_required
        CHECK (pair_id IS NOT NULL OR workflow_key IN ('wf15_item_onboard'));
ALTER TABLE workflow_executions
    ADD COLUMN target_entity_id uuid,
    ADD COLUMN target_step text CHECK (target_step ~ '^[a-z][a-z0-9_]{0,31}$'),
    ADD CONSTRAINT workflow_executions_target_entity_fkey FOREIGN KEY (workspace_id, target_entity_id)
        REFERENCES group_entities (workspace_id, id),
    DROP CONSTRAINT workflow_executions_approval_request_id_key,
    ADD CONSTRAINT workflow_executions_target_key
        UNIQUE NULLS NOT DISTINCT (approval_request_id, target_entity_id, target_step);
CREATE INDEX workflow_executions_target_entity_idx ON workflow_executions (workspace_id, target_entity_id)
    WHERE target_entity_id IS NOT NULL;

-- Per-entity defaults (code rule, uom, tax, category per provider) a proposal starts from.
CREATE TABLE item_templates (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    entity_id    uuid        NOT NULL,
    defaults     jsonb       NOT NULL
        CHECK (jsonb_typeof(defaults) = 'object' AND octet_length(defaults::text) <= 16384),
    updated_by   uuid        NOT NULL REFERENCES users (id),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT item_templates_workspace_id_id_key UNIQUE (workspace_id, id),
    CONSTRAINT item_templates_entity_key UNIQUE (workspace_id, entity_id),
    FOREIGN KEY (workspace_id, entity_id) REFERENCES group_entities (workspace_id, id) ON DELETE CASCADE
);

-- One new item for several entities. Prices are never set (D-W14).
CREATE TABLE item_proposals (
    id                  uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id        uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    label               text        NOT NULL CHECK (char_length(label) BETWEEN 1 AND 200),
    fields              jsonb       NOT NULL
        CHECK (jsonb_typeof(fields) = 'object' AND octet_length(fields::text) <= 16384),
    status              text        NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'blocked',
        'pending_approval', 'approved', 'executing', 'done', 'partially_done', 'failed', 'rejected')),
    requested_by        uuid        NOT NULL REFERENCES users (id),
    approval_request_id uuid,
    item_party_id       uuid,
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT item_proposals_workspace_id_id_key UNIQUE (workspace_id, id),
    FOREIGN KEY (workspace_id, approval_request_id) REFERENCES approval_requests (workspace_id, id),
    FOREIGN KEY (workspace_id, item_party_id) REFERENCES group_parties (workspace_id, id)
);
CREATE INDEX item_proposals_list_idx ON item_proposals (workspace_id, status, id DESC);
CREATE UNIQUE INDEX item_proposals_request_idx ON item_proposals (workspace_id, approval_request_id)
    WHERE approval_request_id IS NOT NULL;

-- One ERP of a proposal: fields resolved for that entity, its execution and the record it made.
CREATE TABLE item_proposal_targets (
    id              uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id    uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    proposal_id     uuid        NOT NULL,
    entity_id       uuid        NOT NULL,
    fields          jsonb       NOT NULL
        CHECK (jsonb_typeof(fields) = 'object' AND octet_length(fields::text) <= 16384),
    status          text        NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'blocked', 'executing', 'done', 'linked', 'failed')),
    blocked_reasons text[]      NOT NULL DEFAULT '{}',
    execution_id    uuid,
    result_ext_id   text        CHECK (char_length(result_ext_id) BETWEEN 1 AND 100),
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT item_proposal_targets_workspace_id_id_key UNIQUE (workspace_id, id),
    CONSTRAINT item_proposal_targets_one_per_entity UNIQUE (proposal_id, entity_id),
    FOREIGN KEY (workspace_id, proposal_id) REFERENCES item_proposals (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, entity_id) REFERENCES group_entities (workspace_id, id),
    FOREIGN KEY (workspace_id, execution_id) REFERENCES workflow_executions (workspace_id, id),
    CHECK ((status = 'blocked') = (cardinality(blocked_reasons) > 0)),
    CHECK (status NOT IN ('done', 'linked') OR result_ext_id IS NOT NULL)
);
CREATE INDEX item_proposal_targets_entity_idx ON item_proposal_targets (workspace_id, entity_id);
CREATE UNIQUE INDEX item_proposal_targets_execution_idx ON item_proposal_targets (workspace_id, execution_id)
    WHERE execution_id IS NOT NULL;
