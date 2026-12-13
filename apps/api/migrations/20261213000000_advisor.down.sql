DROP FUNCTION assistant_session_allowed(uuid,uuid);
DROP TRIGGER assistant_session_scope ON assistant_sessions;
ALTER TABLE assistant_sessions DROP COLUMN access_scope;
DROP TRIGGER advisor_changed ON invoices;
DROP TRIGGER advisor_changed ON journal_entries;
DROP TRIGGER advisor_changed ON accounting_exceptions;
DROP TRIGGER advisor_changed ON accounting_open_items;
DROP TRIGGER advisor_changed ON stocks;
DROP TRIGGER advisor_changed ON inventory_cost_pools;
DROP TRIGGER advisor_changed ON inventory_cost_allocations;
DROP TRIGGER advisor_changed ON purchase_orders;
DROP TRIGGER advisor_changed ON sales_recognitions;
DROP TRIGGER advisor_changed ON sales_returns;
DROP FUNCTION advisor_changed();
DROP TABLE advisor_events, advisor_items, advisor_workspaces;
DROP TRIGGER assistant_scope_on_create ON assistant_conversations;
DROP FUNCTION assistant_set_scope();
ALTER TABLE assistant_conversations DROP COLUMN access_scope;
DROP FUNCTION assistant_access_scope(uuid,uuid);
-- Refuse rollback if advisor schedules exist. Never silently discard a subscription.
-- WF-20 removes its own OR term on rollback. Keep that expression intact.
ALTER TABLE scheduled_reports DROP CONSTRAINT scheduled_reports_report_check,
 ADD CONSTRAINT scheduled_reports_report_check CHECK (
   report IN ('sales_summary','attention','overdue_invoices','stock','cross_erp_exceptions')
   OR report = 'group_customer_statement'
 );

DROP INDEX invoice_pdf_visibility;
DROP FUNCTION visible_workspace_file(files,boolean,boolean);
