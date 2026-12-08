-- RUAHA pays farmers in Tanzanian shillings. A farm workspace (one with a farm membership or
-- village; there is no workspace kind for it) gets a TZS currency as its default. Whole
-- shillings: cash has no cents, so decimals 0.

-- Make TZS the workspace default, adding it when missing. An existing TZS row is reused as is:
-- amounts already stored in it are in its decimals. Idempotent.
CREATE FUNCTION farm_tzs_default(ws uuid) RETURNS void LANGUAGE plpgsql AS $$
DECLARE
    tzs uuid;
BEGIN
    -- Serialise per workspace: two first grants at once must not add two TZS rows.
    PERFORM 1 FROM workspaces WHERE id = ws FOR NO KEY UPDATE;
    SELECT id INTO tzs FROM currencies
    WHERE workspace_id = ws AND lower(asset_type) = 'tzs' AND deleted_at IS NULL
    ORDER BY default_currency DESC, active DESC, created_at, id
    LIMIT 1;
    -- Old default off first: currencies_one_default allows one live default per workspace.
    UPDATE currencies SET default_currency = false, updated_at = now()
    WHERE workspace_id = ws AND default_currency AND deleted_at IS NULL AND id IS DISTINCT FROM tzs;
    IF tzs IS NULL THEN
        INSERT INTO currencies (workspace_id, name, asset_type, symbol_prefix, symbol_suffix,
                                decimals, default_currency, active)
        VALUES (ws, 'Tanzanian Shilling', 'tzs', 'TSh ', 'TZS', 0, true, true);
    ELSE
        UPDATE currencies SET default_currency = true, active = true, updated_at = now()
        WHERE id = tzs AND NOT (default_currency AND active);
    END IF;
END $$;

-- A workspace becomes a farm at its first farm membership. Later grants leave an admin's
-- choice of default alone.
CREATE FUNCTION farm_memberships_first_tzs() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM farm_memberships
                   WHERE workspace_id = NEW.workspace_id AND id <> NEW.id) THEN
        PERFORM farm_tzs_default(NEW.workspace_id);
    END IF;
    RETURN NULL;
END $$;

CREATE TRIGGER farm_memberships_first_tzs AFTER INSERT ON farm_memberships
    FOR EACH ROW EXECUTE FUNCTION farm_memberships_first_tzs();

-- Backfill every farm workspace that exists now.
SELECT farm_tzs_default(w.id) FROM workspaces w
WHERE EXISTS (SELECT 1 FROM farm_memberships m WHERE m.workspace_id = w.id)
   OR EXISTS (SELECT 1 FROM farm_villages v WHERE v.workspace_id = w.id);
