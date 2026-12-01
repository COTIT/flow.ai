-- Zoho Inventory ZW8 (contracts §12.13): a WF-07 pair on one Zoho connection has target = source.
-- Re-states the single-system list (ZW3, Office WF-06, WF-08) with wf07_custom added.
ALTER TABLE integration_pairs
    DROP CONSTRAINT integration_pairs_distinct,
    ADD CONSTRAINT integration_pairs_distinct CHECK (
        source_connection_id <> target_connection_id
        OR workflow_key IN ('wf02_match', 'wf05_report', 'wf06_replenish', 'wf07_custom',
                            'wf08_dispatch'));
