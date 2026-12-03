-- Undoes WF-21 only: drops its tables and cuts its own OR term out of each widened list, whatever
-- siblings OR-ed on before or after (revert order never matters).
DROP TABLE fx_rate_lines;
DROP TABLE fx_tolerances;

CREATE FUNCTION wf21_fx_rates_cut(tbl text, con text, term text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE def text;
BEGIN
    SELECT replace(pg_get_constraintdef(c.oid), ' OR (' || term || ')', '') INTO STRICT def
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, def);
END
$$;
SELECT wf21_fx_rates_cut('review_cases', 'review_cases_reason_check', 'reason = ''fx_rate_differs''::text');
SELECT wf21_fx_rates_cut('review_cases', 'review_cases_workflow_key_check', 'workflow_key = ''wf21_fx_rates''::text');
SELECT wf21_fx_rates_cut('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf21_fx_rates''::text');
SELECT wf21_fx_rates_cut('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf21_fx_rates''::text');
SELECT wf21_fx_rates_cut('ext_records', 'ext_records_kind_check', 'kind = ''currency_rate''::text');
DROP FUNCTION wf21_fx_rates_cut(text, text, text);
