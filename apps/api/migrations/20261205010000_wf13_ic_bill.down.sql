-- Undoes WF-13 only: drops its table and function, cuts its own OR term out of each widened list,
-- whatever siblings OR-ed on before or after (revert order never matters). Fails while WF-13 pairs,
-- requests, executions, account mappings or invoice lines exist; remove them by hand first.
DROP TABLE ic_bill_proposals;
DROP FUNCTION wf13_ic_bill_source_key(jsonb, numeric, text);
DROP FUNCTION wf13_ic_bill_build(uuid, uuid, uuid, text);

CREATE FUNCTION wf13_ic_bill_cut(tbl text, con text, term text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE def text;
BEGIN
    SELECT replace(pg_get_constraintdef(c.oid), ' OR (' || term || ')', '') INTO STRICT def
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, def);
END
$$;
SELECT wf13_ic_bill_cut('integration_mappings', 'integration_mappings_entity_check', 'entity = ''account''::text');
SELECT wf13_ic_bill_cut('integration_pairs', 'integration_pairs_distinct', 'workflow_key = ''wf13_ic_bill''::text');
SELECT wf13_ic_bill_cut('ext_records', 'ext_records_kind_check', 'kind = ''invoice_line''::text');
SELECT wf13_ic_bill_cut('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf13_ic_bill''::text');
SELECT wf13_ic_bill_cut(t, t || '_workflow_key_check', 'workflow_key = ''wf13_ic_bill''::text')
FROM unnest(ARRAY['exchange_expectations', 'workflow_executions', 'approval_requests',
    'integration_pairs']) AS t;
DROP FUNCTION wf13_ic_bill_cut(text, text, text);
