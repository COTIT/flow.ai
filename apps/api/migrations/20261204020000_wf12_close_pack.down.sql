-- Restores exactly the state before WF-12.
DROP TABLE close_pack_lines;
DROP TABLE close_pack_entities;
DROP TABLE close_packs;
DROP TABLE group_account_maps;
DROP TABLE group_accounts;

-- A later sibling's down migration re-creates the constraint without our comment; then our own
-- OR term is cut out of the current definition instead.
CREATE FUNCTION wf12_close_pack_restore(tbl text, con text, term text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT coalesce(substring(obj_description(c.oid, 'pg_constraint') FROM '^wf12_close_pack prev: (.*)$'),
                    replace(pg_get_constraintdef(c.oid), ' OR (' || term || ')', ''))
    INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, prev);
END
$$;
SELECT wf12_close_pack_restore('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf12_close_pack''::text');
SELECT wf12_close_pack_restore('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf12_close_pack''::text');
SELECT wf12_close_pack_restore('ext_records', 'ext_records_kind_check', 'kind = ''tb_line''::text');
DROP FUNCTION wf12_close_pack_restore(text, text, text);
