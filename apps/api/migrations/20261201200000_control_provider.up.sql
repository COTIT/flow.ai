-- CONTROL 360 as a read-only provider (contracts §15.1–§15.2). Its token is sealed under the
-- existing secret name `api_key`, so only the provider CHECK widens.
ALTER TABLE integration_connections
    DROP CONSTRAINT integration_connections_provider_check,
    ADD CONSTRAINT integration_connections_provider_check
        CHECK (provider IN ('odoo', 'netsuite', 'zoho_inventory', 'control_360'));
