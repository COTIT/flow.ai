-- ERPNext as a provider (contracts §13.1–§13.2): provider key and its one sealed secret
-- (`api_secret`; the API key itself is config). After Sayla Office (`…201200000`), so the lists
-- keep `office`.
ALTER TABLE integration_connections
    DROP CONSTRAINT integration_connections_provider_check,
    ADD CONSTRAINT integration_connections_provider_check
        CHECK (provider IN ('odoo', 'netsuite', 'zoho_inventory', 'office', 'erpnext'));

ALTER TABLE integration_secrets
    DROP CONSTRAINT integration_secrets_name_check,
    ADD CONSTRAINT integration_secrets_name_check
        CHECK (name IN ('api_key', 'private_key', 'oauth_refresh', 'api_secret'));
