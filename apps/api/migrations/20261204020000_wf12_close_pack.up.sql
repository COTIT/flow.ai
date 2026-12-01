-- WF-12 group close pack (contracts §16.2, §16.7): Y5 group chart and per-entity account maps,
-- close packs with their entities and trial-balance lines. Lists owned by sibling migrations are
-- widened by OR-ing our values (WF-08 technique); the down migration restores the previous
-- definition kept in each constraint comment. Needs WF-09 (Y1, Y4).

CREATE FUNCTION wf12_close_pack_widen(tbl text, con text, extra text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I CHECK ((%s) OR (%s))',
        tbl, con, con, substring(prev FROM '^CHECK \((.*)\)$'), extra);
    EXECUTE format('COMMENT ON CONSTRAINT %I ON %I IS %L', con, tbl, 'wf12_close_pack prev: ' || prev);
END
$$;

SELECT wf12_close_pack_widen('ext_records', 'ext_records_kind_check', 'kind = ''tb_line''');
SELECT wf12_close_pack_widen('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf12_close_pack''');
SELECT wf12_close_pack_widen('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf12_close_pack''');
DROP FUNCTION wf12_close_pack_widen(text, text, text);

-- Y5: the group's own chart, declared by group finance.
CREATE TABLE group_accounts (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    code         text        NOT NULL CHECK (char_length(code) BETWEEN 1 AND 32),
    name         text        NOT NULL CHECK (char_length(name) BETWEEN 1 AND 200),
    class        text        NOT NULL CHECK (class IN ('asset', 'liability', 'equity', 'income', 'expense')),
    active       boolean     NOT NULL DEFAULT true,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT group_accounts_workspace_id_id_key UNIQUE (workspace_id, id),
    CONSTRAINT group_accounts_code_key UNIQUE (workspace_id, code)
);

-- Y5: one entity account → one group account. No cascade from the group account: a mapped
-- account cannot be removed (409 entity_in_use).
CREATE TABLE group_account_maps (
    id               uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id     uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    entity_id        uuid        NOT NULL,
    account_ext_id   text        NOT NULL CHECK (char_length(account_ext_id) BETWEEN 1 AND 100),
    group_account_id uuid        NOT NULL,
    created_at       timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT group_account_maps_key UNIQUE (workspace_id, entity_id, account_ext_id),
    FOREIGN KEY (workspace_id, entity_id) REFERENCES group_entities (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, group_account_id) REFERENCES group_accounts (workspace_id, id)
);
CREATE INDEX group_account_maps_account_idx ON group_account_maps (workspace_id, group_account_id);

-- One pack per group run: every active entity's trial balance as of the period end.
CREATE TABLE close_packs (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    group_run_id uuid        NOT NULL UNIQUE,
    period_end   date        NOT NULL,
    status       text        NOT NULL DEFAULT 'collecting' CHECK (status IN ('collecting', 'ready', 'stale')),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT close_packs_workspace_id_id_key UNIQUE (workspace_id, id),
    FOREIGN KEY (workspace_id, group_run_id) REFERENCES group_runs (workspace_id, id) ON DELETE CASCADE
);
CREATE INDEX close_packs_period_idx ON close_packs (workspace_id, period_end, created_at DESC);

-- Filled once when the run finishes; `unbalanced` = SQL sum(debit) <> sum(credit), shown, not totalled.
CREATE TABLE close_pack_entities (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    pack_id      uuid        NOT NULL,
    entity_id    uuid        NOT NULL,
    read_run_id  uuid,
    status       text        NOT NULL CHECK (status IN ('fetched', 'missing', 'unbalanced', 'unmapped')),
    UNIQUE (pack_id, entity_id),
    FOREIGN KEY (workspace_id, pack_id) REFERENCES close_packs (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, entity_id) REFERENCES group_entities (workspace_id, id),
    FOREIGN KEY (workspace_id, read_run_id) REFERENCES ext_read_runs (workspace_id, id)
);
CREATE INDEX close_pack_entities_entity_idx ON close_pack_entities (workspace_id, entity_id);
CREATE TRIGGER close_pack_entities_fixed BEFORE UPDATE ON close_pack_entities
    FOR EACH ROW EXECUTE FUNCTION workflow_append_only();

-- One closing balance per entity account and currency, filled by one INSERT … SELECT, never
-- updated. NULL group account = unmapped: listed, never dropped.
CREATE TABLE close_pack_lines (
    id               uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id     uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    pack_id          uuid        NOT NULL,
    entity_id        uuid        NOT NULL,
    account_ext_id   text        NOT NULL CHECK (char_length(account_ext_id) BETWEEN 1 AND 100),
    group_account_id uuid,
    currency_ref     text        NOT NULL CHECK (char_length(currency_ref) BETWEEN 1 AND 64),
    debit            numeric     NOT NULL,
    credit           numeric     NOT NULL,
    CHECK (debit >= 0 AND credit >= 0),
    UNIQUE (pack_id, entity_id, account_ext_id, currency_ref),
    FOREIGN KEY (workspace_id, pack_id) REFERENCES close_packs (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, entity_id) REFERENCES group_entities (workspace_id, id),
    FOREIGN KEY (workspace_id, group_account_id) REFERENCES group_accounts (workspace_id, id)
);
CREATE INDEX close_pack_lines_entity_idx ON close_pack_lines (workspace_id, entity_id);
CREATE INDEX close_pack_lines_account_idx ON close_pack_lines (workspace_id, group_account_id);
CREATE TRIGGER close_pack_lines_fixed BEFORE UPDATE ON close_pack_lines
    FOR EACH ROW EXECUTE FUNCTION workflow_append_only();
