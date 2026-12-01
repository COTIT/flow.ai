-- Restores exactly the state before WF-14.
DROP TABLE dup_bill_candidates;
DROP TABLE vendor_bank_snapshots;
DROP TABLE group_hash_salts;

CREATE FUNCTION wf14_vendor_dedupe_restore(tbl text, con text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT substring(obj_description(c.oid, 'pg_constraint') FROM '^wf14_vendor_dedupe prev: (.*)$') INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, prev);
END
$$;
SELECT wf14_vendor_dedupe_restore('review_cases', 'review_cases_reason_check');
SELECT wf14_vendor_dedupe_restore('review_cases', 'review_cases_workflow_key_check');
SELECT wf14_vendor_dedupe_restore('group_runs', 'group_runs_workflow_key_check');
SELECT wf14_vendor_dedupe_restore('ext_read_runs', 'ext_read_runs_purpose_check');
SELECT wf14_vendor_dedupe_restore('ext_records', 'ext_records_kind_check');
DROP FUNCTION wf14_vendor_dedupe_restore(text, text);
