-- Run the workspace collision report before rollout. Existing records are never merged.
CREATE FUNCTION farm_reference_key(value text) RETURNS text
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
AS $$ SELECT lower(btrim(regexp_replace(value, '[[:space:]]+', ' ', 'g'))) $$;

CREATE UNIQUE INDEX farm_villages_code_normalized ON farm_villages (workspace_id, farm_reference_key(code));
CREATE UNIQUE INDEX farm_crops_code_normalized ON farm_crops (workspace_id, farm_reference_key(code));
CREATE UNIQUE INDEX farm_crops_name_en_normalized ON farm_crops (workspace_id, farm_reference_key(name_en));
CREATE UNIQUE INDEX farm_crops_name_sw_normalized ON farm_crops (workspace_id, farm_reference_key(name_sw));
CREATE UNIQUE INDEX farm_buyers_name_normalized ON farm_buyers (workspace_id, farm_reference_key(name));

CREATE INDEX farm_capacity_effective_idx
  ON farm_village_capacities (village_id, effective_from DESC, created_at DESC, id DESC);
-- is_current records insertion order for old clients. Reads use validity in Tanzania.
CREATE VIEW farm_effective_capacities WITH (security_invoker = true) AS
  SELECT DISTINCT ON (village_id) *
  FROM farm_village_capacities
  WHERE effective_from <= (now() AT TIME ZONE 'Africa/Dar_es_Salaam')::date
  ORDER BY village_id, effective_from DESC, created_at DESC, id DESC;
