-- Undoes WF-10 only: drops its tables and cuts its own OR term out of each widened list, whatever
-- siblings OR-ed on before or after (revert order never matters).
DROP TABLE in_transit_lines;
DROP TABLE in_transit_rules;

CREATE FUNCTION wf10_in_transit_cut(tbl text, con text, term text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE def text;
BEGIN
    SELECT replace(pg_get_constraintdef(c.oid), ' OR (' || term || ')', '') INTO STRICT def
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, def);
END
$$;
SELECT wf10_in_transit_cut('review_cases', 'review_cases_reason_check',
    'reason = ANY (ARRAY[''in_transit_late''::text, ''in_transit_over_received''::text])');
SELECT wf10_in_transit_cut('review_cases', 'review_cases_workflow_key_check', 'workflow_key = ''wf10_in_transit''::text');
SELECT wf10_in_transit_cut('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf10_in_transit''::text');
SELECT wf10_in_transit_cut('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf10_in_transit''::text');
DROP FUNCTION wf10_in_transit_cut(text, text, text);
