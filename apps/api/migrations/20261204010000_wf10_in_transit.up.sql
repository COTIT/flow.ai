-- WF-10 intercompany in-transit tracker (contracts §16.2, §16.6, §16.7): per-direction rules and
-- one line per shipped line of a group run. Lists owned by sibling migrations are widened by OR-ing
-- our values (WF-08 technique); the down migration cuts only our own OR term, so sibling order
-- never matters. Constraint comments are left alone (siblings keep theirs). Needs WF-09, WF-08.

CREATE FUNCTION wf10_in_transit_widen(tbl text, con text, extra text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I CHECK ((%s) OR (%s))',
        tbl, con, con, substring(prev FROM '^CHECK \((.*)\)$'), extra);
END
$$;

SELECT wf10_in_transit_widen('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf10_in_transit''');
SELECT wf10_in_transit_widen('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf10_in_transit''');
SELECT wf10_in_transit_widen('review_cases', 'review_cases_workflow_key_check', 'workflow_key = ''wf10_in_transit''');
SELECT wf10_in_transit_widen('review_cases', 'review_cases_reason_check',
    'reason = ANY (ARRAY[''in_transit_late''::text, ''in_transit_over_received''::text])');
DROP FUNCTION wf10_in_transit_widen(text, text, text);

-- "Entity A ships to entity B; this is how B's receipt names A's shipment." One per direction.
CREATE TABLE in_transit_rules (
    id                     uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id           uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    entity_id              uuid        NOT NULL,
    counterparty_entity_id uuid        NOT NULL,
    link_rule              text        NOT NULL
        CHECK (link_rule IN ('erpnext_reference', 'ref_template', 'sayla_link')),
    template               text        CHECK (char_length(template) BETWEEN 1 AND 200),
    window_days            smallint    NOT NULL DEFAULT 7 CHECK (window_days BETWEEN 1 AND 365),
    created_by             uuid        REFERENCES users (id),
    created_at             timestamptz NOT NULL DEFAULT now(),
    updated_at             timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT in_transit_rules_workspace_id_id_key UNIQUE (workspace_id, id),
    UNIQUE (workspace_id, entity_id, counterparty_entity_id),
    CHECK (entity_id <> counterparty_entity_id),
    CHECK ((link_rule = 'ref_template') = (template IS NOT NULL)),
    CHECK (template IS NULL OR template LIKE '%{shipment}%'),
    FOREIGN KEY (workspace_id, entity_id) REFERENCES group_entities (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, counterparty_entity_id) REFERENCES group_entities (workspace_id, id)
        ON DELETE CASCADE
);
CREATE INDEX in_transit_rules_counterparty_idx ON in_transit_rules (workspace_id, counterparty_entity_id);

-- One shipped line per group run, filled by one INSERT … SELECT (quantities and state in SQL),
-- never updated. Removing a rule removes its lines.
CREATE TABLE in_transit_lines (
    id                 uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id       uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    group_run_id       uuid        NOT NULL,
    rule_id            uuid        NOT NULL,
    ship_record_id     uuid        NOT NULL,
    receipt_record_ids uuid[]      NOT NULL DEFAULT '{}',
    item_party_id      uuid,
    shipped_on         date        NOT NULL,
    shipped_qty        numeric     NOT NULL,
    received_qty       numeric     NOT NULL,
    open_qty           numeric     NOT NULL,
    days_in_transit    integer     NOT NULL,
    state              text        NOT NULL CHECK (state IN ('open', 'partly_received', 'received',
        'over_received', 'unlinked', 'ambiguous')),
    CHECK (state <> 'ambiguous' OR cardinality(receipt_record_ids) > 1),
    UNIQUE (group_run_id, ship_record_id),
    FOREIGN KEY (workspace_id, group_run_id) REFERENCES group_runs (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, rule_id) REFERENCES in_transit_rules (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, ship_record_id) REFERENCES ext_records (workspace_id, id),
    FOREIGN KEY (workspace_id, item_party_id) REFERENCES group_parties (workspace_id, id)
);
CREATE INDEX in_transit_lines_run_idx ON in_transit_lines (workspace_id, group_run_id, state);
CREATE INDEX in_transit_lines_rule_idx ON in_transit_lines (workspace_id, rule_id);
CREATE INDEX in_transit_lines_ship_idx ON in_transit_lines (workspace_id, ship_record_id);
CREATE TRIGGER in_transit_lines_fixed BEFORE UPDATE ON in_transit_lines
    FOR EACH ROW EXECUTE FUNCTION workflow_append_only();
