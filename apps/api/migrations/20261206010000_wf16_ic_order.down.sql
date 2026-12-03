-- Undoes WF-16 only: drops its table and functions, cuts its own OR term out of each widened list,
-- whatever siblings OR-ed on before or after (revert order never matters). Fails while WF-16 pairs,
-- requests, executions or read runs exist; remove them by hand first.
DROP TABLE ic_order_proposals;
DROP FUNCTION wf16_ic_order_source_key(jsonb, numeric, text);
DROP FUNCTION wf16_ic_order_build(uuid, uuid, uuid, text);

CREATE FUNCTION wf16_ic_order_cut(tbl text, con text, term text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE def text;
BEGIN
    SELECT replace(pg_get_constraintdef(c.oid), ' OR (' || term || ')', '') INTO STRICT def
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, def);
END
$$;
SELECT wf16_ic_order_cut('integration_pairs', 'integration_pairs_distinct', 'workflow_key = ''wf16_ic_order''::text');
SELECT wf16_ic_order_cut('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf16_ic_order''::text');
SELECT wf16_ic_order_cut(t, t || '_workflow_key_check', 'workflow_key = ''wf16_ic_order''::text')
FROM unnest(ARRAY['exchange_expectations', 'workflow_executions', 'approval_requests',
    'integration_pairs']) AS t;
DROP FUNCTION wf16_ic_order_cut(text, text, text);
