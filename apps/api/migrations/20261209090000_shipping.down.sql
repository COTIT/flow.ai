DELETE FROM workspace_credentials WHERE path LIKE 'integrations.shipping.%';
ALTER TABLE workspace_credentials DROP CONSTRAINT workspace_credentials_path_check;
ALTER TABLE workspace_credentials ADD CONSTRAINT workspace_credentials_path_check CHECK (path IN (
    'smtp.password', 'integrations.payment.payment_providers.mollie.api_key',
    'integrations.payment.payment_providers.pay.api_code','integrations.payment.payment_providers.pay.api_token',
    'integrations.payment.payment_providers.pay.service_id','integrations.mail.graph.client_secret',
    'integrations.payment.payment_providers.globadyme.sandbox.username',
    'integrations.payment.payment_providers.globadyme.sandbox.password',
    'integrations.payment.payment_providers.globadyme.sandbox.callback_secret',
    'integrations.payment.payment_providers.globadyme.sandbox.previous_callback_secret',
    'integrations.payment.payment_providers.globadyme.production.username',
    'integrations.payment.payment_providers.globadyme.production.password',
    'integrations.payment.payment_providers.globadyme.production.callback_secret',
    'integrations.payment.payment_providers.globadyme.production.previous_callback_secret'));

ALTER TABLE orders
    DROP CONSTRAINT orders_shipment_method_fk,
    DROP COLUMN shipping_vat,
    DROP COLUMN shipping_net,
    DROP COLUMN shipment_method_id;

DROP TABLE shipping_accounts;
DROP TABLE shipping_webhook_inbox;
DROP TABLE shipment_tracking_events;
DROP FUNCTION shipment_tracking_events_append_only();
DROP TABLE shipment_labels;
DROP TABLE shipment_quotes;
