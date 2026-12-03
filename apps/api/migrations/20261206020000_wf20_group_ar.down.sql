-- Undoes WF-20 only: drops its table and schedules, cuts its own OR term out of each widened
-- list, whatever siblings OR-ed on before or after (revert order never matters).
DROP TABLE group_ar_matches;
DELETE FROM scheduled_reports WHERE report = 'group_customer_statement';

CREATE FUNCTION wf20_group_ar_cut(tbl text, con text, term text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE def text;
BEGIN
    SELECT replace(pg_get_constraintdef(c.oid), ' OR (' || term || ')', '') INTO STRICT def
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, def);
END
$$;
SELECT wf20_group_ar_cut('scheduled_reports', 'scheduled_reports_report_check', 'report = ''group_customer_statement''::text');
SELECT wf20_group_ar_cut('review_cases', 'review_cases_reason_check', 'reason = ''payment_other_entity''::text');
SELECT wf20_group_ar_cut('review_cases', 'review_cases_workflow_key_check', 'workflow_key = ''wf20_group_ar''::text');
SELECT wf20_group_ar_cut('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf20_group_ar''::text');
SELECT wf20_group_ar_cut('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf20_group_ar''::text');
SELECT wf20_group_ar_cut('ext_records', 'ext_records_kind_check', 'kind = ''payment''::text');
DROP FUNCTION wf20_group_ar_cut(text, text, text);
