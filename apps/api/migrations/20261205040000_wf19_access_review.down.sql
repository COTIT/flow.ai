-- Undoes WF-19 only: drops its tables and cuts its own OR term out of each widened list, whatever
-- siblings OR-ed on before or after (revert order never matters).
DROP TABLE access_review_lines;
DROP TABLE access_conflict_rules;
DROP TABLE access_right_grants;
DROP TABLE access_rights;

CREATE FUNCTION wf19_access_review_cut(tbl text, con text, term text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE def text;
BEGIN
    SELECT replace(pg_get_constraintdef(c.oid), ' OR (' || term || ')', '') INTO STRICT def
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, def);
END
$$;
SELECT wf19_access_review_cut('review_cases', 'review_cases_reason_check', 'reason = ''access_conflict''::text');
SELECT wf19_access_review_cut('review_cases', 'review_cases_workflow_key_check', 'workflow_key = ''wf19_access_review''::text');
SELECT wf19_access_review_cut('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf19_access_review''::text');
SELECT wf19_access_review_cut('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf19_access_review''::text');
SELECT wf19_access_review_cut('ext_records', 'ext_records_kind_check', 'kind = ''user_grant''::text');
DROP FUNCTION wf19_access_review_cut(text, text, text);
