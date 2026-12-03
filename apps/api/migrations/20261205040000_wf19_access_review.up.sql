-- WF-19 access review across ERPs (contracts §16.2, §16.7): customer-declared rights (each a set
-- of ERP groups / roles per entity), conflict rules (two rights one person must not hold), and
-- the conflict lines of each group run. Read-only: nothing here is written to an ERP.
-- Lists owned by sibling migrations are widened by OR-ing our values (WF-08 technique); the down
-- migration cuts only our own terms. Needs WF-09 (entities, group runs), WF-11 (parties).

CREATE FUNCTION wf19_access_review_widen(tbl text, con text, extra text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I CHECK ((%s) OR (%s))',
        tbl, con, con, substring(prev FROM '^CHECK \((.*)\)$'), extra);
    EXECUTE format('COMMENT ON CONSTRAINT %I ON %I IS %L', con, tbl, 'wf19_access_review prev: ' || prev);
END
$$;

SELECT wf19_access_review_widen('ext_records', 'ext_records_kind_check', 'kind = ''user_grant''');
SELECT wf19_access_review_widen('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf19_access_review''');
SELECT wf19_access_review_widen('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf19_access_review''');
SELECT wf19_access_review_widen('review_cases', 'review_cases_workflow_key_check', 'workflow_key = ''wf19_access_review''');
SELECT wf19_access_review_widen('review_cases', 'review_cases_reason_check', 'reason = ''access_conflict''');
DROP FUNCTION wf19_access_review_widen(text, text, text);

-- A business right the customer names ("creates vendor"), mapped to ERP groups below.
CREATE TABLE access_rights (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    label        text        NOT NULL CHECK (char_length(label) BETWEEN 1 AND 200),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT access_rights_workspace_id_id_key UNIQUE (workspace_id, id)
);
CREATE UNIQUE INDEX access_rights_label_key ON access_rights (workspace_id, lower(label));

-- One ERP group / role of one entity that gives the right (Odoo group id, ERPNext role, Zoho
-- role, NetSuite role). An entity with grants cannot be removed (409 `entity_in_use`).
CREATE TABLE access_right_grants (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    right_id     uuid        NOT NULL,
    entity_id    uuid        NOT NULL,
    grant_ext_id text        NOT NULL CHECK (char_length(grant_ext_id) BETWEEN 1 AND 100),
    created_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT access_right_grants_one UNIQUE (workspace_id, entity_id, grant_ext_id),
    FOREIGN KEY (workspace_id, right_id) REFERENCES access_rights (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, entity_id) REFERENCES group_entities (workspace_id, id)
);
CREATE INDEX access_right_grants_right_idx ON access_right_grants (workspace_id, right_id);

-- Two rights one person must not hold together, in any entities.
CREATE TABLE access_conflict_rules (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    right_a_id   uuid        NOT NULL,
    right_b_id   uuid        NOT NULL,
    label        text        NOT NULL CHECK (char_length(label) BETWEEN 1 AND 200),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT access_conflict_rules_workspace_id_id_key UNIQUE (workspace_id, id),
    CONSTRAINT access_conflict_rules_pair_key UNIQUE (workspace_id, right_a_id, right_b_id),
    CONSTRAINT access_conflict_rules_ordered CHECK (right_a_id < right_b_id),
    FOREIGN KEY (workspace_id, right_a_id) REFERENCES access_rights (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, right_b_id) REFERENCES access_rights (workspace_id, id) ON DELETE CASCADE
);

-- One person (confirmed `person` links only) holding both rights of a rule in one group run.
-- Inactive ERP users are excluded in SQL. One INSERT … SELECT per run, never updated.
CREATE TABLE access_review_lines (
    id              uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id    uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    group_run_id    uuid        NOT NULL,
    person_party_id uuid        NOT NULL,
    person_kind     text        NOT NULL DEFAULT 'person' CHECK (person_kind = 'person'),
    rule_id         uuid        NOT NULL,
    record_ids      uuid[]      NOT NULL CHECK (cardinality(record_ids) >= 2),
    entity_ids      uuid[]      NOT NULL CHECK (cardinality(entity_ids) >= 1),
    created_at      timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT access_review_lines_one UNIQUE (group_run_id, person_party_id, rule_id),
    FOREIGN KEY (workspace_id, group_run_id) REFERENCES group_runs (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, person_party_id, person_kind)
        REFERENCES group_parties (workspace_id, id, kind) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, rule_id) REFERENCES access_conflict_rules (workspace_id, id) ON DELETE CASCADE
);
CREATE INDEX access_review_lines_run_idx ON access_review_lines (workspace_id, group_run_id);
CREATE TRIGGER access_review_lines_fixed BEFORE UPDATE ON access_review_lines
    FOR EACH ROW EXECUTE FUNCTION workflow_append_only();
