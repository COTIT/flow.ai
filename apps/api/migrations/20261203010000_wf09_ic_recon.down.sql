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

-- Cuts only our own OR term out of each widened list, whatever siblings OR-ed on before or after
-- (revert order never matters; the up's constraint comment is gone once a sibling re-creates it).
CREATE FUNCTION wf09_ic_recon_cut(tbl text, con text, term text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE def text;
BEGIN
    SELECT replace(pg_get_constraintdef(c.oid), ' OR (' || term || ')', '') INTO STRICT def
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, def);
END
$$;
SELECT wf09_ic_recon_cut('review_cases', 'review_cases_reason_check', 'reason = ANY (ARRAY[''ic_unmatched''::text, ''ic_currency_differs''::text, ''ic_unverifiable''::text])');
SELECT wf09_ic_recon_cut('review_cases', 'review_cases_workflow_key_check', 'workflow_key = ''wf09_ic_recon''::text');
SELECT wf09_ic_recon_cut('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf09_ic_recon''::text');
SELECT wf09_ic_recon_cut('ext_records', 'ext_records_kind_check', 'kind = ANY (ARRAY[''gl_line''::text, ''account''::text, ''partner''::text])');
DROP FUNCTION wf09_ic_recon_cut(text, text, text);
