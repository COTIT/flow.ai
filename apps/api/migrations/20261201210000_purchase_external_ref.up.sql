-- Sayla Office native provider N2 (contracts §15.2, §15.5): WF-01 writes an Office draft PO
-- once per correlation id, and poll cursors carry opaque ids (Odoo integers, Office uuids).
ALTER TABLE purchase_orders
    ADD COLUMN external_ref text NULL
        CONSTRAINT purchase_orders_external_ref_length CHECK (char_length(external_ref) BETWEEN 1 AND 100);

CREATE UNIQUE INDEX purchase_orders_external_ref
    ON purchase_orders (workspace_id, external_ref) WHERE external_ref IS NOT NULL;

-- D-N7: Cursor.id is text; numeric ids keep their decimal text.
ALTER TABLE integration_poll_cursors
    ALTER COLUMN cursor_id DROP DEFAULT,
    ALTER COLUMN cursor_id TYPE text USING cursor_id::text,
    ALTER COLUMN cursor_id SET DEFAULT '0';
