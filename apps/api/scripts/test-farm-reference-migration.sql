-- Run with psql -X -v ON_ERROR_STOP=1 on a disposable database.
BEGIN;
CREATE SCHEMA farm_reference_test;
SET LOCAL search_path = farm_reference_test;
CREATE TABLE farm_villages (id uuid PRIMARY KEY DEFAULT uuidv7(), workspace_id uuid, code text);
CREATE TABLE farm_crops (LIKE farm_villages INCLUDING ALL, name_en text, name_sw text);
CREATE TABLE farm_buyers (id uuid PRIMARY KEY DEFAULT uuidv7(), workspace_id uuid, name text);
CREATE TABLE farm_village_capacities (id uuid, village_id uuid, effective_from date, created_at timestamptz);
INSERT INTO farm_villages (workspace_id,code) VALUES
    ('00000000-0000-0000-0000-000000000001', 'OLD'), ('00000000-0000-0000-0000-000000000001', ' old ');
\ir ../migrations/20261216092000_farm_reference_integrity.up.sql
DO $$
DECLARE
    ws uuid := '00000000-0000-0000-0000-000000000001';
    key_name text;
BEGIN
    ASSERT (SELECT count(*) FROM farm_villages) = 2;
    UPDATE farm_villages SET code = code;
    INSERT INTO farm_villages (workspace_id, code) VALUES (uuidv7(), 'old');
    BEGIN
        INSERT INTO farm_villages (workspace_id, code) VALUES (ws, 'Old');
        RAISE EXCEPTION 'accepted a third duplicate';
    EXCEPTION WHEN unique_violation THEN
        GET STACKED DIAGNOSTICS key_name = CONSTRAINT_NAME;
        ASSERT key_name = 'farm_villages_code_normalized';
    END;
    UPDATE farm_villages SET code = 'NEW' WHERE code = 'OLD';
    BEGIN
        UPDATE farm_villages SET code = ' old' WHERE code = 'NEW';
        RAISE EXCEPTION 'accepted duplicate on update';
    EXCEPTION WHEN unique_violation THEN NULL;
    END;
    INSERT INTO farm_crops (workspace_id,code,name_en,name_sw) VALUES (ws,'A','Red bean','Maharage');
    BEGIN
        INSERT INTO farm_crops (workspace_id,code,name_en,name_sw) VALUES (ws,'B','red  BEAN','B');
        RAISE EXCEPTION 'accepted duplicate crop';
    EXCEPTION WHEN unique_violation THEN
        GET STACKED DIAGNOSTICS key_name = CONSTRAINT_NAME;
        ASSERT key_name = 'farm_crops_name_en_normalized';
    END;
    BEGIN
        INSERT INTO farm_buyers (workspace_id,name) VALUES (ws,'Acme'), (ws,' ACME ');
        RAISE EXCEPTION 'accepted duplicate in one statement';
    EXCEPTION WHEN unique_violation THEN NULL;
    END;
END $$;
\ir ../migrations/20261216092000_farm_reference_integrity.down.sql
ROLLBACK;
