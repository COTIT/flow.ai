-- WF-21 exchange-rate consistency across ERPs (contracts §16.2, §16.7): a tolerance per currency
-- pair and the rate lines of each group run (one per entity, pair and date). Read-only: Sayla
-- never picks or pushes a rate (D-W19). Rates are `numeric`, normalised and compared in SQL.
-- Lists owned by sibling migrations are widened by OR-ing our values (WF-08 technique); the down
-- migration cuts only our own terms. Needs WF-09 (entities, group runs, case anchors).

CREATE FUNCTION wf21_fx_rates_widen(tbl text, con text, extra text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I CHECK ((%s) OR (%s))',
        tbl, con, con, substring(prev FROM '^CHECK \((.*)\)$'), extra);
    EXECUTE format('COMMENT ON CONSTRAINT %I ON %I IS %L', con, tbl, 'wf21_fx_rates prev: ' || prev);
END
$$;

SELECT wf21_fx_rates_widen('ext_records', 'ext_records_kind_check', 'kind = ''currency_rate''');
SELECT wf21_fx_rates_widen('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf21_fx_rates''');
SELECT wf21_fx_rates_widen('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf21_fx_rates''');
SELECT wf21_fx_rates_widen('review_cases', 'review_cases_workflow_key_check', 'workflow_key = ''wf21_fx_rates''');
SELECT wf21_fx_rates_widen('review_cases', 'review_cases_reason_check', 'reason = ''fx_rate_differs''');
DROP FUNCTION wf21_fx_rates_widen(text, text, text);

-- How far the entities' rates of one pair may spread, in percent of the lowest. No row = exact.
CREATE TABLE fx_tolerances (
    id            uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id  uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    base_ref      text        NOT NULL CHECK (char_length(base_ref) BETWEEN 1 AND 64),
    quote_ref     text        NOT NULL CHECK (char_length(quote_ref) BETWEEN 1 AND 64),
    tolerance_pct numeric     NOT NULL DEFAULT 0 CHECK (tolerance_pct >= 0),
    created_by    uuid        REFERENCES users (id),
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    CHECK (base_ref <> quote_ref),
    CONSTRAINT fx_tolerances_pair_key UNIQUE (workspace_id, base_ref, quote_ref)
);

-- One entity's rate of one pair on the run's date, normalised to "1 base = rate quote" in SQL
-- (G10 orientation per provider); `missing` = no rate for that date in the entity's ERP. One
-- INSERT … SELECT per run, never updated.
CREATE TABLE fx_rate_lines (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    group_run_id uuid        NOT NULL,
    entity_id    uuid        NOT NULL,
    base_ref     text        NOT NULL CHECK (char_length(base_ref) BETWEEN 1 AND 64),
    quote_ref    text        NOT NULL CHECK (char_length(quote_ref) BETWEEN 1 AND 64),
    rate_date    date        NOT NULL,
    record_id    uuid,
    rate         numeric     CHECK (rate > 0),
    state        text        NOT NULL CHECK (state IN ('equal', 'within_tolerance', 'differs', 'missing')),
    created_at   timestamptz NOT NULL DEFAULT now(),
    CHECK ((state = 'missing') = (rate IS NULL)),
    CHECK ((rate IS NULL) = (record_id IS NULL)),
    CONSTRAINT fx_rate_lines_one UNIQUE (group_run_id, entity_id, base_ref, quote_ref, rate_date),
    FOREIGN KEY (workspace_id, group_run_id) REFERENCES group_runs (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, entity_id) REFERENCES group_entities (workspace_id, id),
    FOREIGN KEY (workspace_id, record_id) REFERENCES ext_records (workspace_id, id)
);
CREATE INDEX fx_rate_lines_run_idx ON fx_rate_lines (workspace_id, group_run_id, base_ref, quote_ref);
CREATE INDEX fx_rate_lines_entity_idx ON fx_rate_lines (workspace_id, entity_id);
CREATE INDEX fx_rate_lines_record_idx ON fx_rate_lines (workspace_id, record_id) WHERE record_id IS NOT NULL;
CREATE TRIGGER fx_rate_lines_fixed BEFORE UPDATE ON fx_rate_lines
    FOR EACH ROW EXECUTE FUNCTION workflow_append_only();
