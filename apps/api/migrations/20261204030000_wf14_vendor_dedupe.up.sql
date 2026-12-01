-- WF-14 group vendor dedupe + duplicate bill check (contracts §16.2, §16.7, §16.8): Y7 masked bank
-- values (sealed salt per workspace, last4 + salted hash only) and duplicate bill candidates.
-- Lists owned by sibling migrations are widened by OR-ing our values (WF-08 technique); the down
-- migration restores the previous definition kept in each constraint comment. Needs WF-09, WF-11.

CREATE FUNCTION wf14_vendor_dedupe_widen(tbl text, con text, extra text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I CHECK ((%s) OR (%s))',
        tbl, con, con, substring(prev FROM '^CHECK \((.*)\)$'), extra);
    EXECUTE format('COMMENT ON CONSTRAINT %I ON %I IS %L', con, tbl, 'wf14_vendor_dedupe prev: ' || prev);
END
$$;

SELECT wf14_vendor_dedupe_widen('ext_records', 'ext_records_kind_check', 'kind = ''partner_bank''');
SELECT wf14_vendor_dedupe_widen('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf14_vendor_dedupe''');
SELECT wf14_vendor_dedupe_widen('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf14_vendor_dedupe''');
SELECT wf14_vendor_dedupe_widen('review_cases', 'review_cases_workflow_key_check', 'workflow_key = ''wf14_vendor_dedupe''');
SELECT wf14_vendor_dedupe_widen('review_cases', 'review_cases_reason_check', 'reason = ''duplicate_bill''');
DROP FUNCTION wf14_vendor_dedupe_widen(text, text, text);

-- Y7: one random 32-byte salt per workspace, sealed with CredentialKey path `group:bank_hash_salt`
-- (W-21). Never returned by a route; a DB copy alone cannot rebuild bank numbers from hashes.
CREATE TABLE group_hash_salts (
    workspace_id uuid        PRIMARY KEY REFERENCES workspaces (id) ON DELETE CASCADE,
    key_id       text        NOT NULL CHECK (key_id ~ '^[0-9a-f]{16}$'),
    sealed       bytea       NOT NULL CHECK (octet_length(sealed) BETWEEN 40 AND 200),
    created_at   timestamptz NOT NULL DEFAULT now()
);

-- Y7: one vendor bank record as read; only the last four characters and a salted sha256.
CREATE TABLE vendor_bank_snapshots (
    id             uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id   uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    entity_id      uuid        NOT NULL,
    partner_ext_id text        NOT NULL CHECK (char_length(partner_ext_id) BETWEEN 1 AND 100),
    bank_ext_id    text        NOT NULL CHECK (char_length(bank_ext_id) BETWEEN 1 AND 100),
    read_run_id    uuid        NOT NULL,
    last4          text        NOT NULL CHECK (last4 ~ '^[0-9A-Z]{1,4}$'),
    number_hash    text        NOT NULL CHECK (number_hash ~ '^[0-9a-f]{64}$'),
    fetched_at     timestamptz NOT NULL,
    UNIQUE (read_run_id, bank_ext_id),
    FOREIGN KEY (workspace_id, entity_id) REFERENCES group_entities (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, read_run_id) REFERENCES ext_read_runs (workspace_id, id) ON DELETE CASCADE
);
CREATE INDEX vendor_bank_snapshots_latest_idx
    ON vendor_bank_snapshots (workspace_id, entity_id, partner_ext_id, bank_ext_id, fetched_at DESC);
CREATE INDEX vendor_bank_snapshots_read_idx ON vendor_bank_snapshots (workspace_id, read_run_id);
CREATE TRIGGER vendor_bank_snapshots_fixed BEFORE UPDATE ON vendor_bank_snapshots
    FOR EACH ROW EXECUTE FUNCTION workflow_append_only();

-- Same group vendor, same normalised vendor invoice number, currency and amount in two or more
-- entities. One INSERT … SELECT per group run, never updated.
CREATE TABLE dup_bill_candidates (
    id              uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id    uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    group_run_id    uuid        NOT NULL,
    vendor_party_id uuid        NOT NULL,
    vendor_kind     text        NOT NULL DEFAULT 'vendor' CHECK (vendor_kind = 'vendor'),
    normalized_ref  text        NOT NULL CHECK (char_length(normalized_ref) BETWEEN 1 AND 100),
    currency_ref    text        NOT NULL CHECK (char_length(currency_ref) BETWEEN 1 AND 64),
    amount          numeric     NOT NULL,
    record_ids      uuid[]      NOT NULL CHECK (cardinality(record_ids) >= 2),
    entity_count    smallint    NOT NULL CHECK (entity_count >= 2),
    created_at      timestamptz NOT NULL DEFAULT now(),
    UNIQUE (group_run_id, vendor_party_id, normalized_ref, currency_ref, amount),
    FOREIGN KEY (workspace_id, group_run_id) REFERENCES group_runs (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, vendor_party_id, vendor_kind)
        REFERENCES group_parties (workspace_id, id, kind) ON DELETE CASCADE
);
CREATE INDEX dup_bill_candidates_party_idx ON dup_bill_candidates (workspace_id, vendor_party_id);
CREATE INDEX dup_bill_candidates_run_idx ON dup_bill_candidates (workspace_id, group_run_id);
CREATE TRIGGER dup_bill_candidates_fixed BEFORE UPDATE ON dup_bill_candidates
    FOR EACH ROW EXECUTE FUNCTION workflow_append_only();
