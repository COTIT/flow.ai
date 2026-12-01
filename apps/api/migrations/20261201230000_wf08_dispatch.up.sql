-- WF-08 order dispatch (contracts §14): single-ERP pairs, dispatch plans, plan lines, write steps.
-- Lists owned by sibling migrations are widened by OR-ing our value onto whatever is there, so
-- merge order does not matter. Each widened constraint keeps its previous definition in its
-- comment; the down migration puts exactly that back.

CREATE FUNCTION wf08_widen(tbl text, con text, extra text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I CHECK ((%s) OR (%s))',
        tbl, con, con, substring(prev FROM '^CHECK \((.*)\)$'), extra);
    EXECUTE format('COMMENT ON CONSTRAINT %I ON %I IS %L', con, tbl, 'wf08 prev: ' || prev);
END
$$;

SELECT wf08_widen(t, t || '_workflow_key_check', 'workflow_key = ''wf08_dispatch''')
FROM unnest(ARRAY['integration_pairs', 'approval_policies', 'approval_requests',
    'workflow_executions', 'exchange_expectations']) AS t;
SELECT wf08_widen('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf08_dispatch''');
SELECT wf08_widen('ext_records', 'ext_records_kind_check', 'kind IN (''delivery_move'', ''product_stock'')');
-- Single-ERP pair: target = source (contracts §12.8, ZW3). Widens whichever distinct rule is there.
SELECT wf08_widen('integration_pairs', 'integration_pairs_distinct', 'workflow_key = ''wf08_dispatch''');
DROP FUNCTION wf08_widen(text, text, text);

-- One "can this order ship?" answer with its options. At most one open plan per order.
CREATE TABLE dispatch_plans (
    id                  uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id        uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    pair_id             uuid        NOT NULL,
    order_ref           text        NOT NULL CHECK (char_length(order_ref) BETWEEN 1 AND 300),
    order_name          text        NOT NULL CHECK (char_length(order_name) BETWEEN 1 AND 100),
    picking_ref         text        CHECK (char_length(picking_ref) BETWEEN 1 AND 300),
    picking_name        text        CHECK (char_length(picking_name) BETWEEN 1 AND 100),
    read_run_id         uuid        NOT NULL,
    promised_at         timestamptz,
    status              text        NOT NULL DEFAULT 'proposed' CHECK (status IN ('proposed',
        'pending_approval', 'executing', 'done', 'failed', 'rejected', 'waiting', 'superseded')),
    blocked_reasons     text[]      NOT NULL DEFAULT '{}' CHECK (blocked_reasons <@ ARRAY['order_not_confirmed',
        'no_open_delivery', 'several_deliveries', 'multi_step_route', 'picked_lines']),
    options             text[]      NOT NULL DEFAULT '{}'
        CHECK (options <@ ARRAY['ship_all', 'split', 'wait']),
    option              text        CHECK (option IN ('ship_all', 'split', 'wait')),
    requested_by        uuid        REFERENCES users (id),
    approval_request_id uuid,
    execution_id        uuid,
    result              jsonb       CHECK (jsonb_typeof(result) = 'object' AND octet_length(result::text) <= 4096),
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT dispatch_plans_workspace_id_id_key UNIQUE (workspace_id, id),
    CHECK (status NOT IN ('pending_approval', 'executing', 'done') OR option IN ('ship_all', 'split')),
    CHECK (status <> 'waiting' OR option = 'wait'),
    CHECK (status <> 'done' OR result IS NOT NULL),
    FOREIGN KEY (workspace_id, pair_id) REFERENCES integration_pairs (workspace_id, id),
    FOREIGN KEY (workspace_id, read_run_id) REFERENCES ext_read_runs (workspace_id, id),
    FOREIGN KEY (workspace_id, approval_request_id) REFERENCES approval_requests (workspace_id, id),
    FOREIGN KEY (workspace_id, execution_id) REFERENCES workflow_executions (workspace_id, id)
);
CREATE UNIQUE INDEX dispatch_plans_one_open ON dispatch_plans (workspace_id, pair_id, order_ref)
    WHERE status IN ('proposed', 'pending_approval', 'executing');
CREATE INDEX dispatch_plans_list_idx ON dispatch_plans (workspace_id, status, id DESC);
CREATE INDEX dispatch_plans_request_idx ON dispatch_plans (approval_request_id);
CREATE INDEX dispatch_plans_execution_idx ON dispatch_plans (execution_id);

-- One delivery move per row, quantities in the product's default unit. Written once, never updated.
CREATE TABLE dispatch_plan_lines (
    id            uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id  uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    plan_id       uuid        NOT NULL,
    move_ref      text        NOT NULL CHECK (char_length(move_ref) BETWEEN 1 AND 300),
    product_ref   text        NOT NULL CHECK (char_length(product_ref) BETWEEN 1 AND 300),
    product_label text        NOT NULL CHECK (char_length(product_label) BETWEEN 1 AND 300),
    uom_label     text        NOT NULL CHECK (char_length(uom_label) BETWEEN 1 AND 100),
    open_qty      numeric     NOT NULL CHECK (open_qty >= 0),
    reserved_qty  numeric     NOT NULL CHECK (reserved_qty >= 0),
    free_now_qty  numeric     NOT NULL CHECK (free_now_qty >= 0),
    ship_now_qty  numeric     NOT NULL CHECK (ship_now_qty >= 0),
    backorder_qty numeric     NOT NULL CHECK (backorder_qty >= 0),
    expected_at   timestamptz,
    record_ids    uuid[]      NOT NULL DEFAULT '{}',
    created_at    timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT dispatch_plan_lines_workspace_id_id_key UNIQUE (workspace_id, id),
    UNIQUE (plan_id, move_ref),
    FOREIGN KEY (workspace_id, plan_id) REFERENCES dispatch_plans (workspace_id, id) ON DELETE CASCADE
);
CREATE TRIGGER dispatch_plan_lines_fixed BEFORE UPDATE ON dispatch_plan_lines
    FOR EACH ROW EXECUTE FUNCTION workflow_append_only();

-- Write intent per Odoo call (Q1): the row exists before the call; outcome is set once.
CREATE TABLE dispatch_write_steps (
    id              uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id    uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    execution_id    uuid        NOT NULL,
    attempt_no      smallint    NOT NULL CHECK (attempt_no >= 1),
    step            text        NOT NULL CHECK (step IN ('reserve', 'split', 'note')),
    write_intent_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    sent_at         timestamptz,
    outcome         text        CHECK (outcome IN ('done', 'rejected', 'not_needed', 'ambiguous')),
    evidence        jsonb       CHECK (jsonb_typeof(evidence) = 'object' AND octet_length(evidence::text) <= 4096),
    CONSTRAINT dispatch_write_steps_workspace_id_id_key UNIQUE (workspace_id, id),
    UNIQUE (execution_id, attempt_no, step),
    FOREIGN KEY (workspace_id, execution_id) REFERENCES workflow_executions (workspace_id, id)
);

CREATE FUNCTION dispatch_write_steps_set_once() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE'
       OR (NEW.id, NEW.workspace_id, NEW.execution_id, NEW.attempt_no, NEW.step, NEW.write_intent_at)
          IS DISTINCT FROM
          (OLD.id, OLD.workspace_id, OLD.execution_id, OLD.attempt_no, OLD.step, OLD.write_intent_at)
       OR (OLD.sent_at IS NOT NULL AND NEW.sent_at IS DISTINCT FROM OLD.sent_at)
       OR (OLD.outcome IS NOT NULL AND NEW.outcome IS DISTINCT FROM OLD.outcome)
       OR (OLD.evidence IS NOT NULL AND NEW.evidence IS DISTINCT FROM OLD.evidence) THEN
        RAISE EXCEPTION 'dispatch_write_steps rows are set once' USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER dispatch_write_steps_set_once BEFORE UPDATE OR DELETE ON dispatch_write_steps
    FOR EACH ROW EXECUTE FUNCTION dispatch_write_steps_set_once();

-- Per delivery move of read run `run`: open demand and reserved quantity in the product's default
-- unit, and the free stock it may take (one product's free stock shared in move-id order). Used to
-- build a plan, to re-check it before writing, and to verify the reservation after writing.
CREATE FUNCTION wf08_plan_lines(ws uuid, run uuid)
RETURNS TABLE (rec uuid, ext_id text, item_ref text, open_qty numeric, reserved numeric,
               take numeric, stock_rec uuid, label text, uom text, expected_at timestamptz,
               picked boolean)
LANGUAGE sql STABLE AS $$
    WITH mv AS (
        SELECT r.id AS rec, r.ext_id, r.item_ref, r.qty AS open_qty, r.event_at,
               coalesce((r.raw->>'picked')::boolean, false) AS picked,
               -- `quantity` is in the move unit; scale by product_qty / product_uom_qty.
               CASE WHEN coalesce((r.raw->>'product_uom_qty')::numeric, 0) = 0 THEN 0
                    ELSE (r.raw->>'quantity')::numeric * r.qty / (r.raw->>'product_uom_qty')::numeric
               END AS reserved
        FROM ext_records r
        JOIN ext_records p ON p.workspace_id = r.workspace_id AND p.read_run_id = r.read_run_id
             AND p.kind = 'delivery' AND p.ext_id = r.parent_ext_id
             AND p.raw->>'picking_type_code' = 'outgoing'
        WHERE r.workspace_id = ws AND r.read_run_id = run AND r.kind = 'delivery_move'),
    need AS (
        SELECT mv.*, greatest(mv.open_qty - mv.reserved, 0) AS need,
               coalesce(ps.qty, 0) AS free, ps.id AS stock_rec,
               coalesce(ps.raw->>'display_name', 'Product ' || mv.item_ref) AS label,
               coalesce(ps.raw->'uom_id'->>1, 'Units') AS uom,
               coalesce(sum(greatest(mv.open_qty - mv.reserved, 0)) OVER (
                   PARTITION BY mv.item_ref ORDER BY mv.ext_id::bigint
                   ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0) AS before
        FROM mv
        LEFT JOIN ext_records ps ON ps.workspace_id = ws AND ps.read_run_id = run
             AND ps.kind = 'product_stock' AND ps.ext_id = mv.item_ref)
    SELECT rec, ext_id, item_ref, open_qty, reserved, least(need, greatest(free - before, 0)),
           stock_rec, label, uom, event_at, picked
    FROM need
$$;
