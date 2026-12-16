-- Existing crops have no warning threshold until an administrator sets one.
ALTER TABLE farm_crops
    ADD COLUMN kg_per_tree_limit numeric(12,2) CHECK (kg_per_tree_limit > 0),
    ADD COLUMN kg_per_ha_limit numeric(12,2) CHECK (kg_per_ha_limit > 0);

ALTER TABLE farm_harvest_reports
    ADD COLUMN exception_reason text CHECK (char_length(btrim(exception_reason)) BETWEEN 1 AND 500);
