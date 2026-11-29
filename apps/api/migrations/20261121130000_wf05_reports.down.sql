DROP TABLE report_rows;
DROP TABLE report_runs;
DROP TABLE report_definitions;
DROP TABLE report_join_rules;
DROP TABLE ext_records;
DROP TABLE ext_read_runs;

DELETE FROM scheduled_reports WHERE report = 'cross_erp_exceptions';
ALTER TABLE scheduled_reports DROP CONSTRAINT scheduled_reports_report_check,
    ADD CONSTRAINT scheduled_reports_report_check
        CHECK (report IN ('sales_summary', 'attention', 'overdue_invoices', 'stock'));

DELETE FROM integration_pairs WHERE workflow_key = 'wf05_report';
ALTER TABLE integration_pairs DROP CONSTRAINT integration_pairs_workflow_key_check,
    ADD CONSTRAINT integration_pairs_workflow_key_check CHECK (workflow_key IN ('wf01_purchase'));
ALTER TABLE approval_policies DROP CONSTRAINT approval_policies_workflow_key_check,
    ADD CONSTRAINT approval_policies_workflow_key_check CHECK (workflow_key IN ('wf01_purchase'));
ALTER TABLE approval_requests DROP CONSTRAINT approval_requests_workflow_key_check,
    ADD CONSTRAINT approval_requests_workflow_key_check CHECK (workflow_key IN ('wf01_purchase'));
ALTER TABLE workflow_executions DROP CONSTRAINT workflow_executions_workflow_key_check,
    ADD CONSTRAINT workflow_executions_workflow_key_check CHECK (workflow_key IN ('wf01_purchase'));
