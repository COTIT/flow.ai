-- Shipping attention kinds (docs/api/shipping.md, A4): marks may name a parcel (label id) that
-- went stale or hit an exception, or the workspace whose tracking webhook is down (ref =
-- workspace id: one shipping account per workspace).
ALTER TABLE attention_marks DROP CONSTRAINT attention_marks_kind_check;
ALTER TABLE attention_marks ADD CONSTRAINT attention_marks_kind_check CHECK (kind IN (
    'stock.below_minimum', 'orders.open', 'invoices.overdue', 'till.open_shifts',
    'lots.quarantined', 'webhooks.failed',
    'shipping.stale', 'shipping.exception', 'shipping.webhook'));

CREATE OR REPLACE FUNCTION attention_ref_exists(ws uuid, k text, ref uuid) RETURNS boolean
LANGUAGE sql STABLE AS $$
    SELECT CASE k
        WHEN 'stock.below_minimum' THEN EXISTS (SELECT 1 FROM products
            WHERE workspace_id = ws AND id = ref AND deleted_at IS NULL AND has_stock)
        WHEN 'orders.open' THEN EXISTS (SELECT 1 FROM orders WHERE workspace_id = ws AND id = ref)
        WHEN 'invoices.overdue' THEN EXISTS (SELECT 1 FROM invoices
            WHERE workspace_id = ws AND id = ref AND deleted_at IS NULL)
        WHEN 'till.open_shifts' THEN EXISTS (SELECT 1 FROM drawer_shifts
            WHERE workspace_id = ws AND id = ref)
        WHEN 'lots.quarantined' THEN EXISTS (SELECT 1 FROM lots WHERE workspace_id = ws AND id = ref)
        WHEN 'webhooks.failed' THEN EXISTS (SELECT 1 FROM webhook_deliveries
            WHERE workspace_id = ws AND id = ref)
        WHEN 'shipping.stale' THEN EXISTS (SELECT 1 FROM shipment_labels
            WHERE workspace_id = ws AND id = ref)
        WHEN 'shipping.exception' THEN EXISTS (SELECT 1 FROM shipment_labels
            WHERE workspace_id = ws AND id = ref)
        WHEN 'shipping.webhook' THEN EXISTS (SELECT 1 FROM shipping_accounts
            WHERE workspace_id = ws AND ref = ws)
        ELSE false
    END
$$;

-- Drain: the oldest pending rows of one workspace, and every pending row of one tracker.
CREATE INDEX shipping_webhook_inbox_ws_pending_idx
    ON shipping_webhook_inbox (workspace_id, provider, received_at, id) WHERE status = 'pending';
