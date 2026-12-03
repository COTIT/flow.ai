-- Undoes WF-15 only: drops its tables and Y6 columns, restores one execution per request and the
-- required pair, and cuts its own OR term out of each widened list, whatever siblings OR-ed on
-- before or after (revert order never matters).
DROP TABLE item_proposal_targets;
DROP TABLE item_proposals;
DROP TABLE item_templates;

ALTER TABLE workflow_executions
    DROP CONSTRAINT workflow_executions_target_key,
    ADD CONSTRAINT workflow_executions_approval_request_id_key UNIQUE (approval_request_id),
    DROP COLUMN target_step,
    DROP COLUMN target_entity_id;
ALTER TABLE approval_requests DROP CONSTRAINT approval_requests_pair_required,
    ALTER COLUMN pair_id SET NOT NULL;

CREATE FUNCTION wf15_item_onboard_cut(tbl text, con text, term text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE def text;
BEGIN
    SELECT replace(pg_get_constraintdef(c.oid), ' OR (' || term || ')', '') INTO STRICT def
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I %s', tbl, con, con, def);
END
$$;
SELECT wf15_item_onboard_cut(t, t || '_workflow_key_check', 'workflow_key = ''wf15_item_onboard''::text')
FROM unnest(ARRAY['exchange_expectations', 'workflow_executions', 'approval_requests']) t;
SELECT wf15_item_onboard_cut('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf15_item_onboard''::text');
SELECT wf15_item_onboard_cut('ext_records', 'ext_records_kind_check', 'kind = ''item''::text');
DROP FUNCTION wf15_item_onboard_cut(text, text, text);
