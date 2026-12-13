ALTER TABLE attention_marks DROP CONSTRAINT attention_marks_kind_check;
ALTER TABLE attention_marks ADD CONSTRAINT attention_marks_kind_check CHECK (kind IN ('stock.below_minimum','orders.open','invoices.overdue','till.open_shifts','lots.quarantined','webhooks.failed','shipping.exception','shipping.stale','shipping.webhook','shipping.blocked','invoices.delivery'));

ALTER FUNCTION attention_ref_exists(uuid,text,uuid) RENAME TO attention_base_ref_exists;
CREATE FUNCTION attention_ref_exists(ws uuid, k text, ref uuid) RETURNS boolean
LANGUAGE sql STABLE AS $$
    SELECT attention_base_ref_exists(ws, CASE k
        WHEN 'shipping.blocked' THEN 'orders.open'
        WHEN 'invoices.delivery' THEN 'invoices.overdue'
        ELSE k END, ref)
$$;

CREATE INDEX invoice_delivery_latest ON invoice_deliveries(workspace_id,invoice_id,created_at DESC,id DESC);

-- Identical workspace notifications coalesce within a transaction. No record data leaves Postgres.
CREATE FUNCTION flow_attention_changed() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM pg_notify('flow_attention', CASE WHEN TG_OP = 'DELETE'
        THEN OLD.workspace_id ELSE NEW.workspace_id END::text);
    RETURN NULL;
END
$$;
CREATE TRIGGER flow_attention AFTER INSERT OR UPDATE OR DELETE ON stocks
    FOR EACH ROW EXECUTE FUNCTION flow_attention_changed();
CREATE TRIGGER flow_attention AFTER INSERT OR UPDATE OR DELETE ON products
    FOR EACH ROW EXECUTE FUNCTION flow_attention_changed();
CREATE TRIGGER flow_attention AFTER INSERT OR UPDATE OR DELETE ON warehouses
    FOR EACH ROW EXECUTE FUNCTION flow_attention_changed();
CREATE TRIGGER flow_attention AFTER INSERT OR UPDATE OR DELETE ON lots
    FOR EACH ROW EXECUTE FUNCTION flow_attention_changed();
CREATE TRIGGER flow_attention AFTER INSERT OR UPDATE OR DELETE ON stock_reservations
    FOR EACH ROW EXECUTE FUNCTION flow_attention_changed();
CREATE TRIGGER flow_attention AFTER INSERT OR UPDATE OR DELETE ON orders
    FOR EACH ROW EXECUTE FUNCTION flow_attention_changed();
CREATE TRIGGER flow_attention AFTER INSERT OR UPDATE OR DELETE ON order_lines
    FOR EACH ROW EXECUTE FUNCTION flow_attention_changed();
CREATE TRIGGER flow_attention AFTER INSERT OR UPDATE OR DELETE ON invoices
    FOR EACH ROW EXECUTE FUNCTION flow_attention_changed();
CREATE TRIGGER flow_attention AFTER INSERT OR UPDATE OR DELETE ON invoice_deliveries
    FOR EACH ROW EXECUTE FUNCTION flow_attention_changed();
CREATE TRIGGER flow_attention AFTER INSERT OR UPDATE OR DELETE ON drawer_shifts
    FOR EACH ROW EXECUTE FUNCTION flow_attention_changed();
CREATE TRIGGER flow_attention AFTER INSERT OR UPDATE OR DELETE ON webhook_deliveries
    FOR EACH ROW EXECUTE FUNCTION flow_attention_changed();
CREATE TRIGGER flow_attention AFTER INSERT OR UPDATE OR DELETE ON settings
    FOR EACH ROW EXECUTE FUNCTION flow_attention_changed();
CREATE TRIGGER flow_attention AFTER INSERT OR UPDATE OR DELETE ON attention_marks
    FOR EACH ROW EXECUTE FUNCTION flow_attention_changed();
CREATE TRIGGER flow_attention AFTER INSERT OR UPDATE OR DELETE ON shipment_labels
    FOR EACH ROW EXECUTE FUNCTION flow_attention_changed();
CREATE TRIGGER flow_attention AFTER INSERT OR UPDATE OR DELETE ON shipping_accounts
    FOR EACH ROW EXECUTE FUNCTION flow_attention_changed();
