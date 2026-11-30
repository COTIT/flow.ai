-- Fails while a cursor holds a non-numeric id (an Office uuid).
ALTER TABLE integration_poll_cursors
    ALTER COLUMN cursor_id DROP DEFAULT,
    ALTER COLUMN cursor_id TYPE bigint USING cursor_id::bigint,
    ALTER COLUMN cursor_id SET DEFAULT 0;

DROP INDEX purchase_orders_external_ref;
ALTER TABLE purchase_orders DROP COLUMN external_ref;
