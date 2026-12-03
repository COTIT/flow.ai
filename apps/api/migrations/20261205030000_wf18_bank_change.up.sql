-- WF-18 vendor bank-detail change control (contracts §16.2, §16.6, §16.7): append-only call-back
-- record per review case. Bank values stay in WF-14's vendor_bank_snapshots (Y7: last4 + salted
-- hash). Lists owned by sibling migrations are widened by OR-ing our values (WF-08 technique);
-- the down migration cuts only our own OR term, so sibling order never matters. Needs WF-09, WF-14.

CREATE FUNCTION wf18_bank_change_widen(tbl text, con text, extra text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev text;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO STRICT prev
    FROM pg_constraint c WHERE c.conrelid = tbl::regclass AND c.conname = con;
    EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I, ADD CONSTRAINT %I CHECK ((%s) OR (%s))',
        tbl, con, con, substring(prev FROM '^CHECK \((.*)\)$'), extra);
END
$$;

SELECT wf18_bank_change_widen('ext_read_runs', 'ext_read_runs_purpose_check', 'purpose = ''wf18_bank_change''');
SELECT wf18_bank_change_widen('group_runs', 'group_runs_workflow_key_check', 'workflow_key = ''wf18_bank_change''');
SELECT wf18_bank_change_widen('review_cases', 'review_cases_workflow_key_check', 'workflow_key = ''wf18_bank_change''');
SELECT wf18_bank_change_widen('review_cases', 'review_cases_reason_check', 'reason = ''bank_details_changed''');
DROP FUNCTION wf18_bank_change_widen(text, text, text);

-- "Who called the vendor, on the number from the previous master data, and what they said."
-- Accepting a WF-18 case needs a `confirmed` row recorded by another person (four eyes, W-19).
CREATE TABLE bank_change_callbacks (
    id            uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id  uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    case_id       uuid        NOT NULL,
    recorded_by   uuid        NOT NULL REFERENCES users (id),
    called_at     timestamptz NOT NULL,
    number_source text        NOT NULL DEFAULT 'previous_master_data'
        CHECK (number_source IN ('previous_master_data')),
    contact_name  text        NOT NULL CHECK (char_length(contact_name) BETWEEN 1 AND 200),
    outcome       text        NOT NULL CHECK (outcome IN ('confirmed', 'refused', 'no_answer')),
    note          text        CHECK (char_length(note) BETWEEN 1 AND 2000),
    created_at    timestamptz NOT NULL DEFAULT clock_timestamp(),
    FOREIGN KEY (workspace_id, case_id) REFERENCES review_cases (workspace_id, id) ON DELETE CASCADE
);
CREATE INDEX bank_change_callbacks_case_idx ON bank_change_callbacks (workspace_id, case_id, created_at);
CREATE TRIGGER bank_change_callbacks_fixed BEFORE UPDATE OR DELETE ON bank_change_callbacks
    FOR EACH ROW EXECUTE FUNCTION workflow_append_only();
