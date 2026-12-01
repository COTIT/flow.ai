-- Restores exactly the state before WF-11.
DROP TABLE group_party_links;
DROP TABLE group_parties;

CREATE FUNCTION wf11_customer_view_restore(tbl text, con text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT substring(obj_description(c.oid, 'pg_constraint') FROM '^wf11_customer_view prev: (.*)$') INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, prev);
END
$$;
SELECT wf11_customer_view_restore('group_runs', 'group_runs_workflow_key_check');
SELECT wf11_customer_view_restore('ext_read_runs', 'ext_read_runs_purpose_check');
SELECT wf11_customer_view_restore('ext_records', 'ext_records_kind_check');
DROP FUNCTION wf11_customer_view_restore(text, text);
