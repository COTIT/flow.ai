-- WF-17 group credit exposure check (contracts §16.2, §16.7): one group credit limit per customer
-- party and currency, kept in Sayla only (D-W16), and exposure lines per group run (open invoices +
-- open orders per entity and currency, no FX, D-W04). Lists owned by sibling migrations are widened
-- by OR-ing our values (WF-08 technique); the down migration restores the previous definition kept
-- in each constraint comment. Needs WF-09 (Y1, Y4), WF-11 (Y2).

CREATE FUNCTION wf17_credit_exposure_widen(tbl text, con text, extra text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I CHECK ((%s) OR (%s))',
        tbl, con, con, substring(prev FROM '^CHECK \((.*)\)$'), extra);
    EXECUTE format('COMMENT ON CONSTRAINT %I ON %I IS %L', con, tbl, 'wf17_credit_exposure prev: ' || prev);
END
$$;

SELECT wf17_credit_exposure_widen('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf17_credit_exposure''');
SELECT wf17_credit_exposure_widen('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf17_credit_exposure''');
DROP FUNCTION wf17_credit_exposure_widen(text, text, text);

-- The group limit of one customer party in one currency, in minor units. Never pushed to an ERP.
CREATE TABLE group_credit_limits (
    id                uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id      uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    party_id          uuid        NOT NULL,
    kind              text        NOT NULL DEFAULT 'customer' CHECK (kind = 'customer'),
    currency_ref      text        NOT NULL CHECK (char_length(currency_ref) BETWEEN 1 AND 64),
    limit_minor       bigint      NOT NULL CHECK (limit_minor >= 0),
    currency_decimals smallint    NOT NULL CHECK (currency_decimals BETWEEN 0 AND 6),
    updated_by        uuid        REFERENCES users (id),
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT group_credit_limits_key UNIQUE (workspace_id, party_id, currency_ref),
    FOREIGN KEY (workspace_id, party_id, kind)
        REFERENCES group_parties (workspace_id, id, kind) ON DELETE CASCADE
);

-- One entity's open invoices and open orders of a party in one currency, as read by one group run
-- (SQL sums at run end, never updated). `fresh` = the entity's source succeeded in this run; a
-- failed entity carries its last good lines with fresh = false (never assumed zero).
CREATE TABLE credit_exposure_lines (
    id             uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id   uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    group_run_id   uuid        NOT NULL,
    party_id       uuid        NOT NULL,
    entity_id      uuid        NOT NULL,
    currency_ref   text        NOT NULL CHECK (char_length(currency_ref) BETWEEN 1 AND 64),
    open_invoices  numeric     NOT NULL,
    open_orders    numeric     NOT NULL,
    fresh          boolean     NOT NULL,
    created_at     timestamptz NOT NULL DEFAULT now(),
    UNIQUE (group_run_id, entity_id, currency_ref),
    FOREIGN KEY (workspace_id, group_run_id) REFERENCES group_runs (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, party_id) REFERENCES group_parties (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, entity_id) REFERENCES group_entities (workspace_id, id) ON DELETE CASCADE
);
CREATE INDEX credit_exposure_lines_party_idx
    ON credit_exposure_lines (workspace_id, party_id, entity_id, created_at DESC);
CREATE TRIGGER credit_exposure_lines_fixed BEFORE UPDATE ON credit_exposure_lines
    FOR EACH ROW EXECUTE FUNCTION workflow_append_only();
