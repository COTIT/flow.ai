-- Sayla Office as a native, in-process provider (contracts §15.1-§15.2): no config, no secret,
-- one connection per workspace.
ALTER TABLE integration_connections
    DROP CONSTRAINT integration_connections_provider_check,
    ADD CONSTRAINT integration_connections_provider_check
        CHECK (provider IN ('odoo', 'netsuite', 'zoho_inventory', 'office'));

CREATE UNIQUE INDEX integration_connections_office_one
    ON integration_connections (workspace_id) WHERE provider = 'office';
