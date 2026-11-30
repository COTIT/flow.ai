-- Zoho Inventory as a third provider (contracts §12.1–§12.2): provider key and its one sealed
-- secret (`oauth_refresh` = client secret + refresh token as JSON).
ALTER TABLE integration_connections
    DROP CONSTRAINT integration_connections_provider_check,
    ADD CONSTRAINT integration_connections_provider_check
        CHECK (provider IN ('odoo', 'netsuite', 'zoho_inventory'));

ALTER TABLE integration_secrets
    DROP CONSTRAINT integration_secrets_name_check,
    ADD CONSTRAINT integration_secrets_name_check
        CHECK (name IN ('api_key', 'private_key', 'oauth_refresh'));
