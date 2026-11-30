DROP TABLE replenish_proposals;

-- WF-06 approval and execution history is append-only: a database that has any keeps failing here.
DELETE FROM exchange_expectations WHERE workflow_key = 'wf06_replenish';
DELETE FROM integration_pairs WHERE workflow_key = 'wf06_replenish';
ALTER TABLE exchange_expectations DROP CONSTRAINT exchange_expectations_workflow_key_check,
    ADD CONSTRAINT exchange_expectations_workflow_key_check CHECK (workflow_key IN ('wf01_purchase'));
ALTER TABLE integration_pairs DROP CONSTRAINT integration_pairs_workflow_key_check,
    ADD CONSTRAINT integration_pairs_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock'));
ALTER TABLE approval_policies DROP CONSTRAINT approval_policies_workflow_key_check,
    ADD CONSTRAINT approval_policies_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock'));
ALTER TABLE approval_requests DROP CONSTRAINT approval_requests_workflow_key_check,
    ADD CONSTRAINT approval_requests_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock'));
ALTER TABLE workflow_executions DROP CONSTRAINT workflow_executions_workflow_key_check,
    ADD CONSTRAINT workflow_executions_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock'));
