DROP INDEX review_cases_subject_idx;
DROP TABLE stock_check_lines;
DROP TABLE stock_checks;
DROP TABLE stock_location_scopes;

DELETE FROM integration_mappings WHERE entity = 'stock_location';
ALTER TABLE integration_mappings DROP CONSTRAINT integration_mappings_entity_check,
    ADD CONSTRAINT integration_mappings_entity_check CHECK (entity IN (
        'company', 'vendor', 'product', 'uom', 'currency', 'user', 'location'));
DELETE FROM review_cases WHERE workflow_key = 'wf04_stock';
ALTER TABLE review_cases DROP CONSTRAINT review_cases_workflow_key_check,
    ADD CONSTRAINT review_cases_workflow_key_check CHECK (workflow_key IN ('wf02_match'));
DELETE FROM integration_pairs WHERE workflow_key = 'wf04_stock';
ALTER TABLE integration_pairs DROP CONSTRAINT integration_pairs_workflow_key_check,
    ADD CONSTRAINT integration_pairs_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match'));
ALTER TABLE approval_policies DROP CONSTRAINT approval_policies_workflow_key_check,
    ADD CONSTRAINT approval_policies_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match'));
ALTER TABLE approval_requests DROP CONSTRAINT approval_requests_workflow_key_check,
    ADD CONSTRAINT approval_requests_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match'));
ALTER TABLE workflow_executions DROP CONSTRAINT workflow_executions_workflow_key_check,
    ADD CONSTRAINT workflow_executions_workflow_key_check
        CHECK (workflow_key IN ('wf01_purchase', 'wf05_report', 'wf02_match'));
