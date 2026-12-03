-- Undoes WF-22 only: drops its tables and cuts its own OR term out of each widened list, whatever
-- siblings OR-ed on before or after (revert order never matters). `approval_requests_pair_required`
-- belongs to WF-15: when its down ran first the rule is gone and there is nothing to cut.
DROP TABLE return_proposal_steps;
DROP TABLE return_proposals;

CREATE FUNCTION wf22_return_cut(tbl text, con text, term text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE def text;
BEGIN
    SELECT replace(pg_get_constraintdef(c.oid), ' OR (' || term || ')', '') INTO def
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    IF def IS NOT NULL THEN
        EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, def);
    END IF;
END
$$;
SELECT wf22_return_cut('approval_requests', 'approval_requests_pair_required', 'workflow_key = ''wf22_return''::text');
SELECT wf22_return_cut(t, t || '_workflow_key_check', 'workflow_key = ''wf22_return''::text')
FROM unnest(ARRAY['exchange_expectations', 'workflow_executions', 'approval_requests']) t;
SELECT wf22_return_cut('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf22_return''::text');
SELECT wf22_return_cut('ext_records', 'ext_records_kind_check', 'kind = ''return_doc''::text');
DROP FUNCTION wf22_return_cut(text, text, text);
