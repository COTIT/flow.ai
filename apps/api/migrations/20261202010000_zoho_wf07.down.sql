-- Fails while a single-system wf07_custom pair exists.
ALTER TABLE integration_pairs
    DROP CONSTRAINT integration_pairs_distinct,
    ADD CONSTRAINT integration_pairs_distinct CHECK (
        source_connection_id <> target_connection_id
        OR workflow_key IN ('wf02_match', 'wf05_report', 'wf06_replenish', 'wf08_dispatch'));
