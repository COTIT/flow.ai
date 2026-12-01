-- WF-09 intercompany balance reconciliation (contracts §16.2–16.7): Y1 entity registry, Y4 group
-- runs, IC recon runs and lines, review cases anchored on a group run. Lists owned by sibling
-- migrations are widened by OR-ing our values (WF-08 technique); the down migration restores the
-- previous definition kept in each constraint comment.

CREATE FUNCTION wf09_ic_recon_widen(tbl text, con text, extra text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I CHECK ((%s) OR (%s))',
        tbl, con, con, substring(prev FROM '^CHECK \((.*)\)$'), extra);
    EXECUTE format('COMMENT ON CONSTRAINT %I ON %I IS %L', con, tbl, 'wf09_ic_recon prev: ' || prev);
END
$$;

SELECT wf09_ic_recon_widen('ext_records', 'ext_records_kind_check', 'kind IN (''gl_line'', ''account'', ''partner'')');
SELECT wf09_ic_recon_widen('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf09_ic_recon''');
SELECT wf09_ic_recon_widen('review_cases', 'review_cases_workflow_key_check', 'workflow_key = ''wf09_ic_recon''');
SELECT wf09_ic_recon_widen('review_cases', 'review_cases_reason_check',
    'reason IN (''ic_unmatched'', ''ic_currency_differs'', ''ic_unverifiable'')');
DROP FUNCTION wf09_ic_recon_widen(text, text, text);

-- Y1: one legal entity = one (connection, company/subsidiary/org) the customer declares.
CREATE TABLE group_entities (
    id                      uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id            uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    connection_id           uuid        NOT NULL,
    scope_ref               text        NOT NULL CHECK (char_length(scope_ref) BETWEEN 1 AND 140),
    legal_name              text        NOT NULL CHECK (char_length(legal_name) BETWEEN 1 AND 200),
    functional_currency_ref text        NOT NULL CHECK (char_length(functional_currency_ref) BETWEEN 1 AND 64),
    status                  text        NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'paused')),
    created_by              uuid        NOT NULL REFERENCES users (id),
    created_at              timestamptz NOT NULL DEFAULT now(),
    updated_at              timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT group_entities_workspace_id_id_key UNIQUE (workspace_id, id),
    CONSTRAINT group_entities_scope_key UNIQUE (workspace_id, connection_id, scope_ref),
    FOREIGN KEY (workspace_id, connection_id) REFERENCES integration_connections (workspace_id, id)
);

-- "In entity A's books, entity B is partner P on accounts R/P." Customer-declared, never guessed.
CREATE TABLE group_entity_counterparties (
    id                     uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id           uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    entity_id              uuid        NOT NULL,
    counterparty_entity_id uuid        NOT NULL,
    partner_ext_id         text        NOT NULL CHECK (char_length(partner_ext_id) BETWEEN 1 AND 100),
    receivable_account_ref text        CHECK (char_length(receivable_account_ref) BETWEEN 1 AND 100),
    payable_account_ref    text        CHECK (char_length(payable_account_ref) BETWEEN 1 AND 100),
    created_by             uuid        NOT NULL REFERENCES users (id),
    updated_by             uuid        REFERENCES users (id),
    created_at             timestamptz NOT NULL DEFAULT now(),
    updated_at             timestamptz NOT NULL DEFAULT now(),
    CHECK (entity_id <> counterparty_entity_id),
    UNIQUE (workspace_id, entity_id, counterparty_entity_id),
    UNIQUE (workspace_id, entity_id, partner_ext_id),
    FOREIGN KEY (workspace_id, entity_id) REFERENCES group_entities (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, counterparty_entity_id) REFERENCES group_entities (workspace_id, id)
        ON DELETE CASCADE
);

-- Y4: one multi-entity question; one read run per entity in group_run_sources.
CREATE TABLE group_runs (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    workflow_key text        NOT NULL CHECK (workflow_key IN ('wf09_ic_recon')),
    status       text        NOT NULL DEFAULT 'running'
        CHECK (status IN ('running', 'succeeded', 'partial', 'failed')),
    as_of        date,
    params       jsonb       NOT NULL CHECK (jsonb_typeof(params) = 'object' AND octet_length(params::text) <= 4096),
    params_hash  text        NOT NULL CHECK (params_hash ~ '^[0-9a-f]{64}$'),
    requested_by uuid        REFERENCES users (id),
    error_class  text,
    finished_at  timestamptz,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT group_runs_workspace_id_id_key UNIQUE (workspace_id, id),
    CHECK ((status = 'failed') = (error_class IS NOT NULL)),
    CHECK ((status = 'running') = (finished_at IS NULL))
);
CREATE UNIQUE INDEX group_runs_one_running ON group_runs (workspace_id, workflow_key, params_hash)
    WHERE status = 'running';
CREATE INDEX group_runs_list_idx ON group_runs (workspace_id, workflow_key, created_at DESC);

CREATE TABLE group_run_sources (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    group_run_id uuid        NOT NULL,
    entity_id    uuid        NOT NULL,
    read_run_id  uuid,
    status       text        NOT NULL DEFAULT 'running'
        CHECK (status IN ('running', 'succeeded', 'partial', 'failed', 'skipped')),
    reason       text        CHECK (reason IN ('entity_paused', 'connection_inactive', 'not_supported',
        'row_ceiling', 'page_limit', 'read_failed')),
    fetched_at   timestamptz,
    CHECK ((status IN ('partial', 'failed', 'skipped')) = (reason IS NOT NULL)),
    UNIQUE (group_run_id, entity_id),
    FOREIGN KEY (workspace_id, group_run_id) REFERENCES group_runs (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, entity_id) REFERENCES group_entities (workspace_id, id),
    FOREIGN KEY (workspace_id, read_run_id) REFERENCES ext_read_runs (workspace_id, id)
);
CREATE INDEX group_run_sources_entity_idx ON group_run_sources (workspace_id, entity_id);

-- WF-09: one entity pair, one period end, per group run.
CREATE TABLE ic_recon_runs (
    id                     uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id           uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    group_run_id           uuid        NOT NULL UNIQUE,
    entity_id              uuid        NOT NULL,
    counterparty_entity_id uuid        NOT NULL,
    period_end             date        NOT NULL,
    window_days            smallint    NOT NULL DEFAULT 5 CHECK (window_days BETWEEN 0 AND 31),
    created_at             timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT ic_recon_runs_workspace_id_id_key UNIQUE (workspace_id, id),
    CHECK (entity_id <> counterparty_entity_id),
    FOREIGN KEY (workspace_id, group_run_id) REFERENCES group_runs (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, entity_id) REFERENCES group_entities (workspace_id, id),
    FOREIGN KEY (workspace_id, counterparty_entity_id) REFERENCES group_entities (workspace_id, id)
);
CREATE INDEX ic_recon_runs_pair_idx ON ic_recon_runs (workspace_id, entity_id, counterparty_entity_id);
CREATE INDEX ic_recon_runs_counterparty_idx ON ic_recon_runs (workspace_id, counterparty_entity_id);

-- One snapshot line per row, filled by one INSERT … SELECT, never updated (as match_lines).
CREATE TABLE ic_recon_lines (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    run_id       uuid        NOT NULL,
    side         text        NOT NULL CHECK (side IN ('a', 'b')),
    record_id    uuid        NOT NULL,
    currency_ref text        NOT NULL CHECK (char_length(currency_ref) BETWEEN 1 AND 64),
    amount       numeric     NOT NULL,
    ref          text        CHECK (char_length(ref) <= 200),
    doc_date     date,
    result       text        NOT NULL CHECK (result IN ('matched', 'timing', 'unmatched',
        'currency_differs', 'unverifiable')),
    match_no     integer,
    CHECK ((result IN ('matched', 'timing')) = (match_no IS NOT NULL)),
    UNIQUE (run_id, record_id),
    FOREIGN KEY (workspace_id, run_id) REFERENCES ic_recon_runs (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, record_id) REFERENCES ext_records (workspace_id, id)
);
CREATE INDEX ic_recon_lines_record_idx ON ic_recon_lines (workspace_id, record_id);
CREATE TRIGGER ic_recon_lines_fixed BEFORE UPDATE ON ic_recon_lines
    FOR EACH ROW EXECUTE FUNCTION workflow_append_only();

-- X3 for wave 2 (§16.6, W-6): a case rests on a pair (wave 1) or a group run (wave 2), never both.
ALTER TABLE review_cases
    ALTER COLUMN pair_id DROP NOT NULL,
    ADD COLUMN group_run_id uuid,
    ADD COLUMN entity_id uuid,
    ADD CONSTRAINT review_cases_one_anchor CHECK ((pair_id IS NOT NULL) <> (group_run_id IS NOT NULL)),
    ADD CONSTRAINT review_cases_group_run_fkey FOREIGN KEY (workspace_id, group_run_id)
        REFERENCES group_runs (workspace_id, id),
    ADD CONSTRAINT review_cases_entity_fkey FOREIGN KEY (workspace_id, entity_id)
        REFERENCES group_entities (workspace_id, id);
CREATE INDEX review_cases_group_run_idx ON review_cases (workspace_id, group_run_id);
CREATE INDEX review_cases_entity_idx ON review_cases (workspace_id, entity_id);
