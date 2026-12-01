-- ZW3 (contracts §12.8): a single-system read workflow (Zoho Inventory WF-02 now, WF-05 in ZW4)
-- is a pair whose target is its source. The API allows it only for zoho_inventory sources.
ALTER TABLE integration_pairs
    DROP CONSTRAINT integration_pairs_distinct,
    ADD CONSTRAINT integration_pairs_distinct CHECK (
        source_connection_id <> target_connection_id
        OR workflow_key IN ('wf02_match', 'wf05_report'));
