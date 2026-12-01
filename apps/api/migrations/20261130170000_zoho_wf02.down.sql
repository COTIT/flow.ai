-- Fails while single-system pairs exist; deletes nothing.
ALTER TABLE integration_pairs
    DROP CONSTRAINT integration_pairs_distinct,
    ADD CONSTRAINT integration_pairs_distinct CHECK (source_connection_id <> target_connection_id);
