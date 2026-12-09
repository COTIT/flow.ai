-- Carrier shipping (EasyPost, docs/api/shipping.md): rate quotes per draft shipment, the
-- bought label, append-only tracking events, the webhook inbox, per-workspace webhook health,
-- and the shipping fee on orders. Money is integer minor units of the order currency.

-- One row per rate the provider offered for a draft shipment; the pick is SQL
-- (cheapest eligible). A new quote replaces the shipment's earlier rows.
CREATE TABLE shipment_quotes (
    id                   uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id         uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    shipment_id          uuid        NOT NULL,
    provider             text        NOT NULL CHECK (provider IN ('fake', 'easypost')),
    provider_shipment_id text        NOT NULL CHECK (char_length(provider_shipment_id) BETWEEN 1 AND 128),
    provider_rate_id     text        NOT NULL CHECK (char_length(provider_rate_id) BETWEEN 1 AND 128),
    carrier              text        NOT NULL CHECK (char_length(carrier) BETWEEN 1 AND 128),
    service              text        NOT NULL CHECK (char_length(service) BETWEEN 1 AND 128),
    rate_minor           bigint      NOT NULL CHECK (rate_minor >= 0),
    currency             text        NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    delivery_days        integer     CHECK (delivery_days >= 0),
    eligible             boolean     NOT NULL,
    created_at           timestamptz NOT NULL DEFAULT now(),
    expires_at           timestamptz NOT NULL,
    CONSTRAINT shipment_quotes_workspace_id_id_key UNIQUE (workspace_id, id),
    CONSTRAINT shipment_quotes_rate_key UNIQUE (workspace_id, shipment_id, provider_rate_id),
    CONSTRAINT shipment_quotes_shipment_fk FOREIGN KEY (workspace_id, shipment_id)
        REFERENCES shipments (workspace_id, id) ON DELETE CASCADE
);
CREATE INDEX shipment_quotes_pick_idx
    ON shipment_quotes (workspace_id, shipment_id, eligible, rate_minor, id);

-- The bought label; at most one live (purchased) label per shipment.
CREATE TABLE shipment_labels (
    id                   uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id         uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    shipment_id          uuid        NOT NULL,
    provider             text        NOT NULL CHECK (provider IN ('fake', 'easypost')),
    provider_shipment_id text        NOT NULL CHECK (char_length(provider_shipment_id) BETWEEN 1 AND 128),
    provider_tracker_id  text        CHECK (char_length(provider_tracker_id) BETWEEN 1 AND 128),
    carrier              text        NOT NULL CHECK (char_length(carrier) BETWEEN 1 AND 128),
    service              text        NOT NULL CHECK (char_length(service) BETWEEN 1 AND 128),
    rate_minor           bigint      NOT NULL CHECK (rate_minor >= 0),
    currency             text        NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    tracking_code        text        CHECK (char_length(tracking_code) BETWEEN 1 AND 128),
    public_url           text        CHECK (char_length(public_url) <= 2048),
    label_pdf_file_id    uuid,
    label_zpl_file_id    uuid,
    status               text        NOT NULL DEFAULT 'purchased'
                                     CHECK (status IN ('purchased', 'voided')),
    tracker_status       text        NOT NULL DEFAULT 'unknown' CHECK (tracker_status IN (
                                     'unknown', 'pre_transit', 'in_transit', 'out_for_delivery',
                                     'delivered', 'available_for_pickup', 'return_to_sender',
                                     'failure', 'cancelled', 'error')),
    tracker_status_detail text       CHECK (char_length(tracker_status_detail) <= 128),
    -- Provider's own updated_at: a fetch older than this is ignored (monotonic guard).
    provider_updated_at  timestamptz,
    last_checked_at      timestamptz,
    -- Sweep cadence; NULL = terminal, no more polling.
    next_check_at        timestamptz,
    purchased_by         uuid,
    purchased_at         timestamptz NOT NULL DEFAULT now(),
    voided_at            timestamptz,
    CONSTRAINT shipment_labels_workspace_id_id_key UNIQUE (workspace_id, id),
    CONSTRAINT shipment_labels_void_check CHECK ((status = 'voided') = (voided_at IS NOT NULL)),
    CONSTRAINT shipment_labels_shipment_fk FOREIGN KEY (workspace_id, shipment_id)
        REFERENCES shipments (workspace_id, id),
    CONSTRAINT shipment_labels_pdf_fk FOREIGN KEY (workspace_id, label_pdf_file_id)
        REFERENCES files (workspace_id, id),
    CONSTRAINT shipment_labels_zpl_fk FOREIGN KEY (workspace_id, label_zpl_file_id)
        REFERENCES files (workspace_id, id)
);
CREATE UNIQUE INDEX shipment_labels_live_key
    ON shipment_labels (workspace_id, shipment_id) WHERE status = 'purchased';
CREATE UNIQUE INDEX shipment_labels_tracker_key
    ON shipment_labels (provider, provider_tracker_id) WHERE provider_tracker_id IS NOT NULL;
CREATE INDEX shipment_labels_sweep_idx
    ON shipment_labels (next_check_at) WHERE next_check_at IS NOT NULL;

-- Carrier scan history, append-only.
CREATE TABLE shipment_tracking_events (
    id           uuid        PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    label_id     uuid        NOT NULL,
    occurred_at  timestamptz NOT NULL,
    status       text        NOT NULL CHECK (char_length(status) BETWEEN 1 AND 64),
    status_detail text       CHECK (char_length(status_detail) <= 128),
    message      text        NOT NULL DEFAULT '' CHECK (char_length(message) <= 1000),
    city         text        CHECK (char_length(city) <= 255),
    country      text        CHECK (char_length(country) <= 64),
    created_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT shipment_tracking_events_key UNIQUE (label_id, occurred_at, status, message),
    CONSTRAINT shipment_tracking_events_label_fk FOREIGN KEY (workspace_id, label_id)
        REFERENCES shipment_labels (workspace_id, id) ON DELETE CASCADE
);
CREATE INDEX shipment_tracking_events_label_idx
    ON shipment_tracking_events (workspace_id, label_id, occurred_at DESC);

CREATE FUNCTION shipment_tracking_events_append_only() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'shipment_tracking_events is append-only';
END $$;
CREATE TRIGGER shipment_tracking_events_append_only BEFORE UPDATE ON shipment_tracking_events
    FOR EACH ROW EXECUTE FUNCTION shipment_tracking_events_append_only();

-- Webhook calls waiting for the drain (same shape as payment_webhook_inbox). Only ids are
-- kept: the drain re-fetches the tracker.
CREATE TABLE shipping_webhook_inbox (
    id                uuid        PRIMARY KEY DEFAULT uuidv7(),
    provider          text        NOT NULL CHECK (provider IN ('fake', 'easypost')),
    workspace_id      uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    provider_event_id text        NOT NULL CHECK (char_length(provider_event_id) BETWEEN 1 AND 128),
    tracker_id        text        NOT NULL CHECK (char_length(tracker_id) BETWEEN 1 AND 128),
    status            text        NOT NULL DEFAULT 'pending'
                                  CHECK (status IN ('pending', 'processed', 'rejected')),
    reason            text        CHECK (char_length(reason) <= 255),
    attempts          smallint    NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    received_at       timestamptz NOT NULL DEFAULT now(),
    processed_at      timestamptz,
    CONSTRAINT shipping_webhook_inbox_done_check CHECK ((status = 'pending') = (processed_at IS NULL)),
    CONSTRAINT shipping_webhook_inbox_rejected_check CHECK ((status = 'rejected') = (reason IS NOT NULL)),
    CONSTRAINT shipping_webhook_inbox_event_key UNIQUE (provider, workspace_id, provider_event_id, tracker_id)
) WITH (fillfactor = 70);
CREATE INDEX shipping_webhook_inbox_drain_idx ON shipping_webhook_inbox (received_at, id)
    WHERE status = 'pending';
CREATE INDEX shipping_webhook_inbox_done_idx ON shipping_webhook_inbox (processed_at)
    WHERE status <> 'pending';

-- Per-workspace webhook registration and health.
CREATE TABLE shipping_accounts (
    workspace_id        uuid        PRIMARY KEY REFERENCES workspaces (id) ON DELETE CASCADE,
    provider            text        NOT NULL CHECK (provider IN ('fake', 'easypost')),
    webhook_id          text        CHECK (char_length(webhook_id) BETWEEN 1 AND 128),
    webhook_url         text        CHECK (char_length(webhook_url) <= 2048),
    webhook_disabled_at timestamptz,
    last_webhook_at     timestamptz,
    last_health_at      timestamptz,
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now()
);

-- Shipping fee the customer chose at checkout (net + VAT, minor units, included in total).
ALTER TABLE orders
    ADD COLUMN shipment_method_id uuid,
    ADD COLUMN shipping_net bigint NOT NULL DEFAULT 0 CHECK (shipping_net >= 0),
    ADD COLUMN shipping_vat bigint NOT NULL DEFAULT 0 CHECK (shipping_vat >= 0),
    ADD CONSTRAINT orders_shipment_method_fk FOREIGN KEY (workspace_id, shipment_method_id)
        REFERENCES shipment_methods (workspace_id, id);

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
    'integrations.payment.payment_providers.globadyme.production.previous_callback_secret',
    'integrations.shipping.easypost.api_key',
    'integrations.shipping.easypost.webhook_secret'));
