-- Undoes WF-18 only: drops its table and cuts its own OR term out of each widened list, whatever
-- siblings OR-ed on before or after (revert order never matters).
DROP TABLE bank_change_callbacks;

CREATE FUNCTION wf18_bank_change_cut(tbl text, con text, term text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE def text;
BEGIN
    SELECT replace(pg_get_constraintdef(c.oid), ' OR (' || term || ')', '') INTO STRICT def
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, def);
END
$$;
SELECT wf18_bank_change_cut('review_cases', 'review_cases_reason_check', 'reason = ''bank_details_changed''::text');
SELECT wf18_bank_change_cut('review_cases', 'review_cases_workflow_key_check', 'workflow_key = ''wf18_bank_change''::text');
SELECT wf18_bank_change_cut('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf18_bank_change''::text');
SELECT wf18_bank_change_cut('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf18_bank_change''::text');
DROP FUNCTION wf18_bank_change_cut(text, text, text);
