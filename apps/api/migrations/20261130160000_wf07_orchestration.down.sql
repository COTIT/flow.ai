-- Restores the lists as left by 20261130150000_wf06_replenish (merge order in the up file).
ALTER TABLE workflow_events DROP CONSTRAINT workflow_events_anchor_check;
ALTER TABLE workflow_events DISABLE TRIGGER workflow_events_fixed;
DELETE FROM workflow_events WHERE run_id IS NOT NULL AND execution_id IS NULL
    AND approval_request_id IS NULL;
ALTER TABLE workflow_events ENABLE TRIGGER workflow_events_fixed;
DROP INDEX workflow_events_run_idx;
ALTER TABLE workflow_events DROP CONSTRAINT workflow_events_run_fk, DROP COLUMN run_id,
    ADD CONSTRAINT workflow_events_check CHECK (execution_id IS NOT NULL OR approval_request_id IS NOT NULL);

DROP TABLE workflow_run_steps;
DROP TABLE workflow_runs;
DROP TABLE workflow_definition_versions;
DROP FUNCTION workflow_definition_versions_frozen();
DROP TABLE workflow_definitions;

DELETE FROM workflow_incidents WHERE kind = 'waiting_data';
ALTER TABLE workflow_incidents DROP CONSTRAINT workflow_incidents_kind_check,
    ADD CONSTRAINT workflow_incidents_kind_check CHECK (kind IN (
        'duplicate_obligation_risk', 'target_conflict', 'source_gone_after_execution',
        'connection_unhealthy', 'odoo_control_drift', 'source_changed_during_write',
        'source_changed_after_execution', 'tax_variance',
        'exchange_late', 'exchange_failed', 'auth_failure', 'permission_denied', 'rate_limited',
        'mapping_invalid'));
DELETE FROM integration_mappings WHERE entity = 'customer';
ALTER TABLE integration_mappings DROP CONSTRAINT integration_mappings_entity_check,
    ADD CONSTRAINT integration_mappings_entity_check CHECK (entity IN (
        'company', 'vendor', 'product', 'uom', 'currency', 'user', 'location', 'stock_location'));
DELETE FROM exchange_expectations WHERE workflow_key = 'wf07_custom';
ALTER TABLE exchange_expectations DROP CONSTRAINT exchange_expectations_workflow_key_check,
    ADD CONSTRAINT exchange_expectations_workflow_key_check CHECK (workflow_key IN
        ('wf01_purchase', 'wf06_replenish'));

DELETE FROM integration_pairs WHERE workflow_key = 'wf07_custom';
ALTER TABLE integration_pairs DROP CONSTRAINT integration_pairs_workflow_key_check,
    ADD CONSTRAINT integration_pairs_workflow_key_check CHECK (workflow_key IN
        ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock', 'wf06_replenish'));
ALTER TABLE approval_policies DROP CONSTRAINT approval_policies_workflow_key_check,
    ADD CONSTRAINT approval_policies_workflow_key_check CHECK (workflow_key IN
        ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock', 'wf06_replenish'));
ALTER TABLE approval_requests DROP CONSTRAINT approval_requests_workflow_key_check,
    ADD CONSTRAINT approval_requests_workflow_key_check CHECK (workflow_key IN
        ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock', 'wf06_replenish'));
ALTER TABLE workflow_executions DROP CONSTRAINT workflow_executions_workflow_key_check,
    ADD CONSTRAINT workflow_executions_workflow_key_check CHECK (workflow_key IN
        ('wf01_purchase', 'wf05_report', 'wf02_match', 'wf04_stock', 'wf06_replenish'));
