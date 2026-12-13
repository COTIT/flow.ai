-- Roll out per workspace. Read-only unless workflow changes are explicitly enabled.
CREATE TABLE advisor_workspaces (
 workspace_id uuid PRIMARY KEY REFERENCES workspaces(id) ON DELETE CASCADE,
 next_check timestamptz NOT NULL DEFAULT now(),
 actions boolean NOT NULL DEFAULT false
);
CREATE TABLE advisor_items (
 workspace_id uuid NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
 key text NOT NULL, active boolean NOT NULL DEFAULT true,
 assignee uuid REFERENCES users(id) ON DELETE SET NULL, due date,
 status text NOT NULL DEFAULT 'open' CHECK(status IN ('open','assigned','in_progress','resolved')),
 snoozed_until timestamptz, version bigint NOT NULL DEFAULT 1,
 PRIMARY KEY(workspace_id,key)
);
CREATE TABLE advisor_events (
 workspace_id uuid NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
 key text NOT NULL, version bigint NOT NULL, actor uuid, recorded_at timestamptz NOT NULL DEFAULT now(),
 snapshot jsonb NOT NULL, PRIMARY KEY(workspace_id,key,version)
);

-- A transcript is free text. Withhold the entire conversation when its original
-- grant set no longer matches, including titles, search hits and resume context.
CREATE FUNCTION assistant_access_scope(ws uuid, member_id uuid) RETURNS text[]
LANGUAGE sql STABLE AS $$
 SELECT ARRAY(
  SELECT 'owner' FROM workspaces WHERE id=ws AND created_by_user_id=member_id
  UNION SELECT 'grant:' || p.permission FROM team_members m JOIN teams t ON t.id=m.team_id
   JOIN team_permissions p ON p.team_id=t.id
   WHERE t.workspace_id=ws AND t.deleted_at IS NULL AND m.user_id=member_id
  UNION SELECT 'farm:' || f.role || ':' || coalesce(f.village_id::text,'')
   FROM farm_memberships f WHERE f.workspace_id=ws AND f.user_id=member_id AND f.revoked_at IS NULL
  ORDER BY 1
 )
$$;
ALTER TABLE assistant_conversations ADD COLUMN access_scope text[];
CREATE FUNCTION assistant_set_scope() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 NEW.access_scope := assistant_access_scope(NEW.workspace_id,NEW.user_id);
 RETURN NEW;
END $$;
CREATE TRIGGER assistant_scope_on_create BEFORE INSERT ON assistant_conversations
 FOR EACH ROW EXECUTE FUNCTION assistant_set_scope();
-- Fail closed for legacy transcripts and active provider sessions of unknown scope.
ALTER TABLE assistant_sessions ADD COLUMN access_scope text[];
CREATE TRIGGER assistant_session_scope BEFORE INSERT ON assistant_sessions
 FOR EACH ROW EXECUTE FUNCTION assistant_set_scope();
CREATE FUNCTION assistant_session_allowed(ws uuid, sid uuid) RETURNS boolean
LANGUAGE sql STABLE AS $$
 SELECT EXISTS (SELECT FROM assistant_sessions s WHERE s.workspace_id=ws AND s.id=sid
  AND s.access_scope=assistant_access_scope(ws,s.user_id))
$$;

CREATE INDEX advisor_workspaces_due ON advisor_workspaces(next_check,workspace_id);
-- Existing scheduler coalesces all changes while a workspace is due. The claim
-- commits before analysis so a new change during a scan queues another pass.
CREATE FUNCTION advisor_changed() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 UPDATE advisor_workspaces SET next_check=now()
 WHERE workspace_id=COALESCE(NEW.workspace_id,OLD.workspace_id) AND next_check>now();
 RETURN NULL;
END $$;
CREATE TRIGGER advisor_changed AFTER INSERT OR UPDATE OR DELETE ON invoices FOR EACH ROW EXECUTE FUNCTION advisor_changed();
CREATE TRIGGER advisor_changed AFTER INSERT OR UPDATE OR DELETE ON journal_entries FOR EACH ROW EXECUTE FUNCTION advisor_changed();
CREATE TRIGGER advisor_changed AFTER INSERT OR UPDATE OR DELETE ON accounting_exceptions FOR EACH ROW EXECUTE FUNCTION advisor_changed();
CREATE TRIGGER advisor_changed AFTER INSERT OR UPDATE OR DELETE ON accounting_open_items FOR EACH ROW EXECUTE FUNCTION advisor_changed();
CREATE TRIGGER advisor_changed AFTER INSERT OR UPDATE OR DELETE ON stocks FOR EACH ROW EXECUTE FUNCTION advisor_changed();
CREATE TRIGGER advisor_changed AFTER INSERT OR UPDATE OR DELETE ON inventory_cost_pools FOR EACH ROW EXECUTE FUNCTION advisor_changed();
CREATE TRIGGER advisor_changed AFTER INSERT OR UPDATE OR DELETE ON inventory_cost_allocations FOR EACH ROW EXECUTE FUNCTION advisor_changed();
CREATE TRIGGER advisor_changed AFTER INSERT OR UPDATE OR DELETE ON purchase_orders FOR EACH ROW EXECUTE FUNCTION advisor_changed();
CREATE TRIGGER advisor_changed AFTER INSERT OR UPDATE OR DELETE ON sales_recognitions FOR EACH ROW EXECUTE FUNCTION advisor_changed();
CREATE TRIGGER advisor_changed AFTER INSERT OR UPDATE OR DELETE ON sales_returns FOR EACH ROW EXECUTE FUNCTION advisor_changed();
-- WF-20 removes its own OR term on rollback. Keep that expression intact.
ALTER TABLE scheduled_reports DROP CONSTRAINT scheduled_reports_report_check,
 ADD CONSTRAINT scheduled_reports_report_check CHECK (
   report IN ('sales_summary','attention','overdue_invoices','stock','cross_erp_exceptions')
   OR report = 'group_customer_statement'
   OR report = 'financial_advisor'
 );

-- Generic file permissions cannot grant access to a financial export or invoice.
CREATE FUNCTION visible_workspace_file(f files, may_export boolean, may_invoice boolean)
RETURNS boolean LANGUAGE sql STABLE AS $$
 SELECT (f.expires_at IS NULL OR f.expires_at>now())
   AND (may_export OR f.meta->>'kind' IS DISTINCT FROM 'invoice_export')
   AND (may_invoice OR NOT EXISTS (SELECT FROM invoices i WHERE i.workspace_id=f.workspace_id AND i.pdf_file_id=f.id))
$$;
CREATE INDEX invoice_pdf_visibility ON invoices(workspace_id,pdf_file_id) WHERE pdf_file_id IS NOT NULL;
