-- Restores exactly the state before WF-17.
DROP TABLE credit_exposure_lines;
DROP TABLE group_credit_limits;

-- Cuts only our own OR term out of each widened list, whatever siblings OR-ed on before or after
-- (revert order never matters; the up's constraint comment is gone once a sibling re-creates it).
CREATE FUNCTION wf17_credit_exposure_cut(tbl text, con text, term text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE def text;
BEGIN
    SELECT replace(pg_get_constraintdef(c.oid), ' OR (' || term || ')', '') INTO STRICT def
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, def);
END
$$;
SELECT wf17_credit_exposure_cut('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf17_credit_exposure''::text');
SELECT wf17_credit_exposure_cut('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf17_credit_exposure''::text');
DROP FUNCTION wf17_credit_exposure_cut(text, text, text);
