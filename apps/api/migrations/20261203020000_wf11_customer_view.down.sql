-- Restores exactly the state before WF-11.
DROP TABLE group_party_links;
DROP TABLE group_parties;

-- Cuts only our own OR term out of each widened list, whatever siblings OR-ed on before or after
-- (revert order never matters; the up's constraint comment is gone once a sibling re-creates it).
CREATE FUNCTION wf11_customer_view_cut(tbl text, con text, term text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE def text;
BEGIN
    SELECT replace(pg_get_constraintdef(c.oid), ' OR (' || term || ')', '') INTO STRICT def
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, def);
END
$$;
SELECT wf11_customer_view_cut('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf11_customer_view''::text');
SELECT wf11_customer_view_cut('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf11_customer_view''::text');
SELECT wf11_customer_view_cut('ext_records', 'ext_records_kind_check', 'kind = ''partner''::text');
DROP FUNCTION wf11_customer_view_cut(text, text, text);
