-- WF-13 intercompany invoice → draft mirror bill (contracts §16.2, §16.3, §16.10): one proposal per
-- posted IC customer invoice; after approval one draft bill in the other entity (W1, X4). Lists owned
-- by sibling migrations are widened by OR-ing our values (WF-08 technique); the down migration cuts
-- only our own OR term, so sibling order never matters. Needs WF-09 (group entities), WF-08.

CREATE FUNCTION wf13_ic_bill_widen(tbl text, con text, extra text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I CHECK ((%s) OR (%s))',
        tbl, con, con, substring(prev FROM '^CHECK \((.*)\)$'), extra);
END
$$;

-- X6 "the four" minus policies (§16.1), plus expectations.
SELECT wf13_ic_bill_widen(t, t || '_workflow_key_check', 'workflow_key = ''wf13_ic_bill''')
FROM unnest(ARRAY['integration_pairs', 'approval_requests', 'workflow_executions',
    'exchange_expectations']) AS t;
SELECT wf13_ic_bill_widen('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf13_ic_bill''');
SELECT wf13_ic_bill_widen('ext_records', 'ext_records_kind_check', 'kind = ''invoice_line''');
-- Two entities may sit in one connection (Odoo companies, NetSuite subsidiaries, ERPNext companies).
SELECT wf13_ic_bill_widen('integration_pairs', 'integration_pairs_distinct', 'workflow_key = ''wf13_ic_bill''');
-- Source revenue account → target expense account (V3a owns `account`, V4a reads it).
SELECT wf13_ic_bill_widen('integration_mappings', 'integration_mappings_entity_check', 'entity = ''account''');
DROP FUNCTION wf13_ic_bill_widen(text, text, text);

-- Source part of a proposal (amount, currency, lines without the target ids): equal parts mean the
-- source invoice did not change, so a rescan keeps the proposal instead of superseding it.
CREATE FUNCTION wf13_ic_bill_source_key(lines jsonb, amount numeric, currency text) RETURNS text
LANGUAGE sql IMMUTABLE AS $$
    SELECT md5(concat_ws('|', amount::text, currency, (
        SELECT string_agg(concat_ws(':', l->>'source_line_ext_id', l#>>'{item,source_id}',
                   l#>>'{uom,source_id}', l#>>'{account,source_id}', l->>'qty', l->>'price_unit',
                   l->>'subtotal'), ',' ORDER BY n)
        FROM jsonb_array_elements(lines) WITH ORDINALITY AS x(l, n))))
$$;

-- One would-be proposal per posted invoice of `partner` in read run `run` (contracts §16.10): lines
-- with pair mappings (`product`, `uom`, `account`, `currency`), the untaxed amount as read (or the
-- line sum when the ERP gives none), and the reasons that block it. NetSuite lines are stored as
-- read (income negative, raw `negate`); the sign flips here.
CREATE FUNCTION wf13_ic_bill_build(ws uuid, run uuid, pair uuid, partner text)
RETURNS TABLE (ext_id text, currency_ref text, currency_decimals smallint, amount numeric,
               lines jsonb, reasons text[])
LANGUAGE sql STABLE AS $$
    WITH h AS (
        SELECT r.ext_id, coalesce((r.raw->>'credit_note')::boolean, false) AS credit,
               r.currency_ref AS cur, coalesce((r.raw->>'decimals')::smallint, 2::smallint) AS dec,
               r.amount
        FROM ext_records r
        WHERE r.workspace_id = ws AND r.read_run_id = run AND r.kind = 'invoice'
          AND r.state = 'posted' AND r.parent_ext_id = partner
    ), l AS (
        SELECT r.parent_ext_id AS inv, r.ext_id, r.item_ref, r.uom_ref, r.raw->>'account' AS account,
               r.raw->>'label' AS label, (r.raw->>'price_unit')::numeric AS price,
               CASE WHEN (r.raw->>'negate')::boolean THEN -r.qty ELSE r.qty END AS qty,
               CASE WHEN (r.raw->>'negate')::boolean THEN -r.amount ELSE r.amount END AS sub,
               mi.target_id AS item_t, mu.target_id AS uom_t, ma.target_id AS acc_t
        FROM ext_records r
        LEFT JOIN integration_mappings mi ON mi.workspace_id = ws AND mi.pair_id = pair
             AND mi.entity = 'product' AND mi.source_id = r.item_ref
        LEFT JOIN integration_mappings mu ON mu.workspace_id = ws AND mu.pair_id = pair
             AND mu.entity = 'uom' AND mu.source_id = r.uom_ref
        LEFT JOIN integration_mappings ma ON ma.workspace_id = ws AND ma.pair_id = pair
             AND ma.entity = 'account' AND ma.source_id = r.raw->>'account'
        WHERE r.workspace_id = ws AND r.read_run_id = run AND r.kind = 'invoice_line'
          AND r.parent_ext_id IN (SELECT h.ext_id FROM h)
    )
    SELECT h.ext_id, coalesce(mc.target_id, h.cur, 'XXX'), h.dec, a.amount,
           coalesce(x.lines, '[]'::jsonb),
           array_remove(ARRAY[
               CASE WHEN h.credit THEN 'credit_note' END,
               CASE WHEN h.cur IS NULL THEN 'unmapped:currency:' END,
               CASE WHEN a.amount * power(10::numeric, h.dec)
                         <> trunc(a.amount * power(10::numeric, h.dec)) THEN 'amount_not_exact' END
           ], NULL) || x.reasons
    FROM h
    LEFT JOIN integration_mappings mc ON mc.workspace_id = ws AND mc.pair_id = pair
         AND mc.entity = 'currency' AND mc.source_id = h.cur
    CROSS JOIN LATERAL (
        SELECT jsonb_agg(jsonb_build_object(
                   'source_line_ext_id', l.ext_id,
                   'item', jsonb_build_object('source_id', l.item_ref, 'target_id', l.item_t,
                                              'label', l.label),
                   'uom', jsonb_build_object('source_id', l.uom_ref, 'target_id', l.uom_t),
                   'account', jsonb_build_object('source_id', l.account, 'target_id', l.acc_t),
                   'qty', l.qty::text, 'price_unit', l.price::text, 'subtotal', l.sub::text)
                   ORDER BY l.ext_id) AS lines,
               coalesce(ARRAY(
                   SELECT DISTINCT u FROM l l2, unnest(ARRAY[
                       CASE WHEN l2.item_ref IS NOT NULL AND l2.item_t IS NULL
                            THEN 'unmapped:item:' || l2.item_ref END,
                       CASE WHEN l2.uom_ref IS NOT NULL AND l2.uom_t IS NULL
                            THEN 'unmapped:uom:' || l2.uom_ref END,
                       CASE WHEN l2.account IS NOT NULL AND l2.acc_t IS NULL
                            THEN 'unmapped:account:' || l2.account END]) u
                   WHERE l2.inv = h.ext_id AND u IS NOT NULL ORDER BY u), '{}') AS reasons
        FROM l WHERE l.inv = h.ext_id
    ) x
    CROSS JOIN LATERAL (
        SELECT coalesce(h.amount, (SELECT sum(l.sub) FROM l WHERE l.inv = h.ext_id), 0) AS amount
    ) a
$$;

CREATE TABLE ic_bill_proposals (
    id                   uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id         uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    pair_id              uuid        NOT NULL,
    source_entity_id     uuid        NOT NULL,
    target_entity_id     uuid        NOT NULL,
    source_record_ext_id text        NOT NULL CHECK (char_length(source_record_ext_id) BETWEEN 1 AND 100),
    source_read_run_id   uuid        NOT NULL,
    lines                jsonb       NOT NULL
        CHECK (jsonb_typeof(lines) = 'array' AND octet_length(lines::text) <= 262144),
    currency_ref         text        NOT NULL CHECK (char_length(currency_ref) BETWEEN 1 AND 64),
    currency_decimals    smallint    NOT NULL CHECK (currency_decimals BETWEEN 0 AND 6),
    amount               numeric     NOT NULL,
    status               text        NOT NULL CHECK (status IN ('draft', 'blocked', 'pending_approval',
        'approved', 'executing', 'done', 'failed', 'rejected', 'superseded')),
    blocked_reasons      text[]      NOT NULL DEFAULT '{}',
    approval_request_id  uuid,
    execution_id         uuid,
    result_ext_id        text        CHECK (char_length(result_ext_id) BETWEEN 1 AND 100),
    created_at           timestamptz NOT NULL DEFAULT now(),
    updated_at           timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT ic_bill_proposals_workspace_id_id_key UNIQUE (workspace_id, id),
    CHECK (source_entity_id <> target_entity_id),
    CHECK ((status = 'blocked') = (cardinality(blocked_reasons) > 0)),
    CHECK (status <> 'done' OR result_ext_id IS NOT NULL),
    FOREIGN KEY (workspace_id, pair_id) REFERENCES integration_pairs (workspace_id, id),
    FOREIGN KEY (workspace_id, source_entity_id) REFERENCES group_entities (workspace_id, id),
    FOREIGN KEY (workspace_id, target_entity_id) REFERENCES group_entities (workspace_id, id),
    FOREIGN KEY (workspace_id, source_read_run_id) REFERENCES ext_read_runs (workspace_id, id),
    FOREIGN KEY (workspace_id, approval_request_id) REFERENCES approval_requests (workspace_id, id),
    FOREIGN KEY (workspace_id, execution_id) REFERENCES workflow_executions (workspace_id, id)
);
CREATE UNIQUE INDEX ic_bill_proposals_one_open
    ON ic_bill_proposals (workspace_id, source_entity_id, source_record_ext_id)
    WHERE status IN ('draft', 'blocked', 'pending_approval', 'approved', 'executing');
CREATE INDEX ic_bill_proposals_list_idx ON ic_bill_proposals (workspace_id, status, updated_at DESC);
CREATE INDEX ic_bill_proposals_pair_idx ON ic_bill_proposals (workspace_id, pair_id);
CREATE INDEX ic_bill_proposals_request_idx ON ic_bill_proposals (approval_request_id);
CREATE INDEX ic_bill_proposals_execution_idx ON ic_bill_proposals (execution_id);
