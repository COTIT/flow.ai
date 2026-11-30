-- Sayla Office WF-06 (contracts §15.9): an Office-only replenishment pair has target = source.
-- Adds wf06_replenish to the single-system list ZW3 (20261130170000) introduced.
ALTER TABLE integration_pairs
    DROP CONSTRAINT integration_pairs_distinct,
    ADD CONSTRAINT integration_pairs_distinct CHECK (
        source_connection_id <> target_connection_id
        OR workflow_key IN ('wf02_match', 'wf05_report', 'wf06_replenish'));
