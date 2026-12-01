-- Restores exactly the state before WF-09. Fails while wave-2 review cases exist (pair_id NOT NULL
-- again, decisions are append-only); remove them by hand first.
DROP INDEX review_cases_entity_idx;
DROP INDEX review_cases_group_run_idx;
ALTER TABLE review_cases
    DROP CONSTRAINT review_cases_entity_fkey,
    DROP CONSTRAINT review_cases_group_run_fkey,
    DROP CONSTRAINT review_cases_one_anchor,
    DROP COLUMN entity_id,
    DROP COLUMN group_run_id,
    ALTER COLUMN pair_id SET NOT NULL;

DROP TABLE ic_recon_lines;
DROP TABLE ic_recon_runs;
DROP TABLE group_run_sources;
DROP TABLE group_runs;
DROP TABLE group_entity_counterparties;
DROP TABLE group_entities;

CREATE FUNCTION wf09_ic_recon_restore(tbl text, con text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT substring(obj_description(c.oid, 'pg_constraint') FROM '^wf09_ic_recon prev: (.*)$') INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, prev);
END
$$;
SELECT wf09_ic_recon_restore('review_cases', 'review_cases_reason_check');
SELECT wf09_ic_recon_restore('review_cases', 'review_cases_workflow_key_check');
SELECT wf09_ic_recon_restore('ext_read_runs', 'ext_read_runs_purpose_check');
SELECT wf09_ic_recon_restore('ext_records', 'ext_records_kind_check');
DROP FUNCTION wf09_ic_recon_restore(text, text);
