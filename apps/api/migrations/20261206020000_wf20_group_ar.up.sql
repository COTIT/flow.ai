-- WF-20 group receivables (contracts §16.2, §16.7): an unapplied customer payment in one entity
-- whose amount equals an open invoice of the same group customer (Y2, confirmed links) in another
-- entity, per group run. Read-only: Sayla books no journal (D-W18). The group statement (open
-- items per entity, ageing buckets) is SQL at read time and is mailed through scheduled reports.
-- Lists owned by sibling migrations are widened by OR-ing our values (WF-08 technique); the down
-- migration cuts only our own terms. Needs WF-09 (entities, group runs), WF-11 (parties).

CREATE FUNCTION wf20_group_ar_widen(tbl text, con text, extra text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I CHECK ((%s) OR (%s))',
        tbl, con, con, substring(prev FROM '^CHECK \((.*)\)$'), extra);
    EXECUTE format('COMMENT ON CONSTRAINT %I ON %I IS %L', con, tbl, 'wf20_group_ar prev: ' || prev);
END
$$;

SELECT wf20_group_ar_widen('ext_records', 'ext_records_kind_check', 'kind = ''payment''');
SELECT wf20_group_ar_widen('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf20_group_ar''');
SELECT wf20_group_ar_widen('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf20_group_ar''');
SELECT wf20_group_ar_widen('review_cases', 'review_cases_workflow_key_check', 'workflow_key = ''wf20_group_ar''');
SELECT wf20_group_ar_widen('review_cases', 'review_cases_reason_check', 'reason = ''payment_other_entity''');
SELECT wf20_group_ar_widen('scheduled_reports', 'scheduled_reports_report_check',
    'report = ''group_customer_statement''');
DROP FUNCTION wf20_group_ar_widen(text, text, text);

-- One unapplied payment (entity A) and the open invoices of the same group customer in other
-- entities whose open amount equals the unapplied amount, same currency (no FX, D-W04). Filled by
-- one INSERT … SELECT per run, never updated. A case opens only for `single`.
CREATE TABLE group_ar_matches (
    id                 uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id       uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    group_run_id       uuid        NOT NULL,
    payment_record_id  uuid        NOT NULL,
    invoice_record_ids uuid[]      NOT NULL CHECK (cardinality(invoice_record_ids) >= 1),
    customer_party_id  uuid        NOT NULL,
    state              text        NOT NULL CHECK (state IN ('single', 'ambiguous')),
    created_at         timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT group_ar_matches_one UNIQUE (group_run_id, payment_record_id),
    CONSTRAINT group_ar_matches_state CHECK ((state = 'ambiguous') = (cardinality(invoice_record_ids) > 1)),
    FOREIGN KEY (workspace_id, group_run_id) REFERENCES group_runs (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, payment_record_id) REFERENCES ext_records (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, customer_party_id) REFERENCES group_parties (workspace_id, id) ON DELETE CASCADE
);
CREATE INDEX group_ar_matches_run_idx ON group_ar_matches (workspace_id, group_run_id);
CREATE TRIGGER group_ar_matches_fixed BEFORE UPDATE ON group_ar_matches
    FOR EACH ROW EXECUTE FUNCTION workflow_append_only();
