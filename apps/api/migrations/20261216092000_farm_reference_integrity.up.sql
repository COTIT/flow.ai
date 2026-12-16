-- Run the workspace collision report before rollout. Existing records are never merged.
CREATE FUNCTION farm_reference_key(value text) RETURNS text
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
AS $$ SELECT lower(btrim(regexp_replace(value, '[[:space:]]+', ' ', 'g'))) $$;

CREATE INDEX farm_villages_code_normalized ON farm_villages (workspace_id, farm_reference_key(code));
CREATE INDEX farm_crops_code_normalized ON farm_crops (workspace_id, farm_reference_key(code));
CREATE INDEX farm_crops_name_en_normalized ON farm_crops (workspace_id, farm_reference_key(name_en));
CREATE INDEX farm_crops_name_sw_normalized ON farm_crops (workspace_id, farm_reference_key(name_sw));
CREATE INDEX farm_buyers_name_normalized ON farm_buyers (workspace_id, farm_reference_key(name));

-- Legacy rows can share a key. Do not rewrite them or let a third row join.
-- Serialize reference writes per workspace and table. The separate query after
-- the lock sees the previous writer's commit at the API's READ COMMITTED level.
CREATE FUNCTION farm_guard_reference() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    field text;
    normalized text;
    conflict boolean;
BEGIN
    FOREACH field IN ARRAY TG_ARGV LOOP
        normalized := farm_reference_key(to_jsonb(NEW) ->> field);
        IF TG_OP = 'UPDATE' AND NEW.workspace_id = OLD.workspace_id
           AND normalized = farm_reference_key(to_jsonb(OLD) ->> field) THEN
            CONTINUE;
        END IF;
        IF current_setting('transaction_isolation') NOT IN ('read committed', 'read uncommitted') THEN
            RAISE EXCEPTION 'Farm reference changes require read committed isolation' USING ERRCODE = '25000';
        END IF;
        PERFORM pg_advisory_xact_lock(hashtextextended(TG_TABLE_NAME || NEW.workspace_id::text, 0));
        EXECUTE format('SELECT EXISTS (SELECT FROM %I.%I WHERE workspace_id = $1
                        AND farm_reference_key(%I) = $2 AND id <> $3)',
                       TG_TABLE_SCHEMA, TG_TABLE_NAME, field)
           INTO conflict USING NEW.workspace_id, normalized, NEW.id;
        IF conflict THEN
            RAISE unique_violation USING MESSAGE = 'Reference already exists',
                CONSTRAINT = TG_TABLE_NAME || '_' || field || '_normalized';
        END IF;
    END LOOP;
    RETURN NEW;
END $$;

CREATE TRIGGER farm_guard_reference AFTER INSERT OR UPDATE OF workspace_id, code ON farm_villages
    FOR EACH ROW EXECUTE FUNCTION farm_guard_reference('code');
CREATE TRIGGER farm_guard_reference AFTER INSERT OR UPDATE OF workspace_id, code, name_en, name_sw ON farm_crops
    FOR EACH ROW EXECUTE FUNCTION farm_guard_reference('code', 'name_en', 'name_sw');
CREATE TRIGGER farm_guard_reference AFTER INSERT OR UPDATE OF workspace_id, name ON farm_buyers
    FOR EACH ROW EXECUTE FUNCTION farm_guard_reference('name');

CREATE INDEX farm_capacity_effective_idx
  ON farm_village_capacities (village_id, effective_from DESC, created_at DESC, id DESC);
-- is_current records insertion order for old clients. Reads use validity in Tanzania.
CREATE VIEW farm_effective_capacities WITH (security_invoker = true) AS
  SELECT DISTINCT ON (village_id) *
  FROM farm_village_capacities
  WHERE effective_from <= (now() AT TIME ZONE 'Africa/Dar_es_Salaam')::date
  ORDER BY village_id, effective_from DESC, created_at DESC, id DESC;
