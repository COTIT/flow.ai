-- Restores exactly the state before WF-17.
DROP TABLE credit_exposure_lines;
DROP TABLE group_credit_limits;

CREATE FUNCTION wf17_credit_exposure_restore(tbl text, con text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT substring(obj_description(c.oid, 'pg_constraint') FROM '^wf17_credit_exposure prev: (.*)$') INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, prev);
END
$$;
SELECT wf17_credit_exposure_restore('group_runs', 'group_runs_workflow_key_check');
SELECT wf17_credit_exposure_restore('ext_read_runs', 'ext_read_runs_purpose_check');
DROP FUNCTION wf17_credit_exposure_restore(text, text);
