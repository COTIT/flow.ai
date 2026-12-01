-- Restores exactly the state before WF-12.
DROP TABLE close_pack_lines;
DROP TABLE close_pack_entities;
DROP TABLE close_packs;
DROP TABLE group_account_maps;
DROP TABLE group_accounts;

CREATE FUNCTION wf12_close_pack_restore(tbl text, con text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT substring(obj_description(c.oid, 'pg_constraint') FROM '^wf12_close_pack prev: (.*)$') INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, prev);
END
$$;
SELECT wf12_close_pack_restore('group_runs', 'group_runs_workflow_key_check');
SELECT wf12_close_pack_restore('ext_read_runs', 'ext_read_runs_purpose_check');
SELECT wf12_close_pack_restore('ext_records', 'ext_records_kind_check');
DROP FUNCTION wf12_close_pack_restore(text, text);
