-- Restores exactly the state before WF-14.
DROP TABLE dup_bill_candidates;
DROP TABLE vendor_bank_snapshots;
DROP TABLE group_hash_salts;

-- Cuts only our own OR term out of each widened list, whatever siblings OR-ed on before or after
-- (revert order never matters; the up's constraint comment is gone once a sibling re-creates it).
CREATE FUNCTION wf14_vendor_dedupe_cut(tbl text, con text, term text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE def text;
BEGIN
    SELECT replace(pg_get_constraintdef(c.oid), ' OR (' || term || ')', '') INTO STRICT def
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, def);
END
$$;
SELECT wf14_vendor_dedupe_cut('review_cases', 'review_cases_reason_check', 'reason = ''duplicate_bill''::text');
SELECT wf14_vendor_dedupe_cut('review_cases', 'review_cases_workflow_key_check', 'workflow_key = ''wf14_vendor_dedupe''::text');
SELECT wf14_vendor_dedupe_cut('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf14_vendor_dedupe''::text');
SELECT wf14_vendor_dedupe_cut('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf14_vendor_dedupe''::text');
SELECT wf14_vendor_dedupe_cut('ext_records', 'ext_records_kind_check', 'kind = ''partner_bank''::text');
DROP FUNCTION wf14_vendor_dedupe_cut(text, text, text);
