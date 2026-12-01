-- WF-11 customer view across every ERP (contracts §16.2, §16.5): Y2 group master keys. Lists owned
-- by sibling migrations are widened by OR-ing our values (WF-08 technique); the down migration
-- restores the previous definition kept in each constraint comment. Needs WF-09 (Y1, Y4).

CREATE FUNCTION wf11_customer_view_widen(tbl text, con text, extra text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I CHECK ((%s) OR (%s))',
        tbl, con, con, substring(prev FROM '^CHECK \((.*)\)$'), extra);
    EXECUTE format('COMMENT ON CONSTRAINT %I ON %I IS %L', con, tbl, 'wf11_customer_view prev: ' || prev);
END
$$;

SELECT wf11_customer_view_widen('ext_records', 'ext_records_kind_check', 'kind = ''partner''');
SELECT wf11_customer_view_widen('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf11_customer_view''');
SELECT wf11_customer_view_widen('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf11_customer_view''');
DROP FUNCTION wf11_customer_view_widen(text, text, text);

-- Y2: one group customer / vendor / item / person across entities.
CREATE TABLE group_parties (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    kind         text        NOT NULL CHECK (kind IN ('customer', 'vendor', 'item', 'person')),
    label        text        NOT NULL CHECK (char_length(label) BETWEEN 1 AND 200),
    -- NULL = created by the scan.
    created_by   uuid        REFERENCES users (id),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT group_parties_workspace_id_id_key UNIQUE (workspace_id, id),
    CONSTRAINT group_parties_workspace_id_id_kind_key UNIQUE (workspace_id, id, kind)
);
CREATE INDEX group_parties_kind_idx ON group_parties (workspace_id, kind, label);

-- One ERP record of a party in one entity. Suggestions come from SQL key equality only; a person
-- confirms (never automatic).
CREATE TABLE group_party_links (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    party_id     uuid        NOT NULL,
    kind         text        NOT NULL CHECK (kind IN ('customer', 'vendor', 'item', 'person')),
    entity_id    uuid        NOT NULL,
    ext_id       text        NOT NULL CHECK (char_length(ext_id) BETWEEN 1 AND 100),
    match_basis  text        NOT NULL CHECK (match_basis IN ('manual', 'tax_id', 'bank_hash', 'code', 'email')),
    match_key    text        CHECK (char_length(match_key) BETWEEN 1 AND 200),
    status       text        NOT NULL DEFAULT 'suggested' CHECK (status IN ('suggested', 'confirmed', 'rejected')),
    decided_by   uuid        REFERENCES users (id),
    decided_at   timestamptz,
    reason       text        CHECK (char_length(reason) BETWEEN 1 AND 2000),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT group_party_links_workspace_id_id_key UNIQUE (workspace_id, id),
    -- A rejected row stays, so the same record is never suggested again for this party.
    CONSTRAINT group_party_links_no_dup UNIQUE (workspace_id, party_id, entity_id, ext_id),
    CONSTRAINT group_party_links_party_fkey FOREIGN KEY (workspace_id, party_id, kind)
        REFERENCES group_parties (workspace_id, id, kind) ON DELETE CASCADE,
    CONSTRAINT group_party_links_entity_fkey FOREIGN KEY (workspace_id, entity_id)
        REFERENCES group_entities (workspace_id, id),
    CHECK ((match_basis = 'manual') = (match_key IS NULL)),
    CHECK ((status IN ('confirmed', 'rejected')) = (decided_by IS NOT NULL AND decided_at IS NOT NULL))
);
CREATE UNIQUE INDEX group_party_links_one_confirmed ON group_party_links (workspace_id, entity_id, kind, ext_id)
    WHERE status = 'confirmed';
-- Entity FK probe (entity delete / "in use") and the per-entity view.
CREATE INDEX group_party_links_entity_idx ON group_party_links (workspace_id, entity_id);
