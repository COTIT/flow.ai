-- Restores exactly the state before WF-08. Fails while WF-08 rows exist (approvals, executions and
-- events are append-only); remove them by hand first.
DROP FUNCTION wf08_plan_lines(uuid, uuid);
DROP TABLE dispatch_write_steps;
DROP FUNCTION dispatch_write_steps_set_once();
DROP TABLE dispatch_plan_lines;
DROP TABLE dispatch_plans;

CREATE FUNCTION wf08_restore(tbl text, con text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT substring(obj_description(c.oid, 'pg_constraint') FROM '^wf08 prev: (.*)$') INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, prev);
END
$$;
SELECT wf08_restore(t, t || '_workflow_key_check')
FROM unnest(ARRAY['integration_pairs', 'approval_policies', 'approval_requests',
    'workflow_executions', 'exchange_expectations']) AS t;
SELECT wf08_restore('ext_read_runs', 'ext_read_runs_purpose_check');
SELECT wf08_restore('ext_records', 'ext_records_kind_check');
SELECT wf08_restore('integration_pairs', 'integration_pairs_distinct');
DROP FUNCTION wf08_restore(text, text);
