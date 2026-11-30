-- Fails while Office connections exist; deletes nothing.
DROP INDEX integration_connections_office_one;

ALTER TABLE integration_connections
    DROP CONSTRAINT integration_connections_provider_check,
    ADD CONSTRAINT integration_connections_provider_check
        CHECK (provider IN ('odoo', 'netsuite', 'zoho_inventory'));
