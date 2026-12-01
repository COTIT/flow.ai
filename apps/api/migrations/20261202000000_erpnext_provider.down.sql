-- Restores the Sayla Office lists; fails while ERPNext rows exist (deletes nothing).
ALTER TABLE integration_secrets
    DROP CONSTRAINT integration_secrets_name_check,
    ADD CONSTRAINT integration_secrets_name_check
        CHECK (name IN ('api_key', 'private_key', 'oauth_refresh'));

ALTER TABLE integration_connections
    DROP CONSTRAINT integration_connections_provider_check,
    ADD CONSTRAINT integration_connections_provider_check
        CHECK (provider IN ('odoo', 'netsuite', 'zoho_inventory', 'office'));
