-- Restores exactly the state before WF-08. Fails while WF-08 rows exist (approvals, executions and
-- events are append-only); remove them by hand first.
DROP FUNCTION wf08_plan_lines(uuid, uuid);
DROP TABLE dispatch_write_steps;
DROP FUNCTION dispatch_write_steps_set_once();
DROP TABLE dispatch_plan_lines;
DROP TABLE dispatch_plans;

-- Cuts only our own OR term out of each widened list, whatever siblings OR-ed on before or after
-- (the up's constraint comment is gone once a sibling re-creates the constraint).
CREATE FUNCTION wf08_cut(tbl text, con text, term text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE def text;
BEGIN
    SELECT replace(pg_get_constraintdef(c.oid), ' OR (' || term || ')', '') INTO STRICT def
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, def);
END
$$;
SELECT wf08_cut(t, t || '_workflow_key_check', 'workflow_key = ''wf08_dispatch''::text')
FROM unnest(ARRAY['integration_pairs', 'approval_policies', 'approval_requests',
    'workflow_executions', 'exchange_expectations']) AS t;
SELECT wf08_cut('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf08_dispatch''::text');
SELECT wf08_cut('ext_records', 'ext_records_kind_check',
    'kind = ANY (ARRAY[''delivery_move''::text, ''product_stock''::text])');
DROP FUNCTION wf08_cut(text, text, text);

-- Single-system list: ZW8 (20261202010000) re-states it as one IN list, so no OR term is left to
-- cut; put back the Office WF-06 (20261201220000) list.
ALTER TABLE integration_pairs
    DROP CONSTRAINT integration_pairs_distinct,
    ADD CONSTRAINT integration_pairs_distinct CHECK (
        source_connection_id <> target_connection_id
        OR workflow_key IN ('wf02_match', 'wf05_report', 'wf06_replenish'));
