-- No policy or reminder text is assumed for existing workspaces.
CREATE TABLE farm_privacy_notices (
    workspace_id uuid NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    revision integer NOT NULL CHECK (revision > 0),
    text_en text NOT NULL CHECK (char_length(btrim(text_en)) BETWEEN 1 AND 10000),
    text_sw text NOT NULL CHECK (char_length(btrim(text_sw)) BETWEEN 1 AND 10000),
    reminder_en text CHECK (char_length(btrim(reminder_en)) BETWEEN 1 AND 320),
    reminder_sw text CHECK (char_length(btrim(reminder_sw)) BETWEEN 1 AND 320),
    published_by uuid NOT NULL REFERENCES users(id),
    published_at timestamptz NOT NULL DEFAULT now(),
    CHECK ((reminder_en IS NULL) = (reminder_sw IS NULL)),
    PRIMARY KEY (workspace_id, revision)
);

CREATE TABLE farm_privacy_choices (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid NOT NULL,
    revision integer NOT NULL,
    user_id uuid NOT NULL REFERENCES users(id),
    accepted boolean NOT NULL,
    sms boolean NOT NULL,
    phone text,
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CHECK (NOT sms OR (accepted AND phone IS NOT NULL)),
    FOREIGN KEY (workspace_id, revision) REFERENCES farm_privacy_notices(workspace_id, revision) ON DELETE CASCADE
);
CREATE INDEX farm_choice_latest ON farm_privacy_choices (workspace_id,user_id,revision,recorded_at DESC,id DESC);

-- Photos are retrieved only on request. Never place image data in the demand audit or list.
CREATE TABLE farm_demand_photos (
    id uuid PRIMARY KEY,
    demand_id uuid NOT NULL REFERENCES farm_buyer_demands(id) ON DELETE CASCADE,
    jpeg bytea NOT NULL CHECK (octet_length(jpeg) BETWEEN 1 AND 300000),
    caption text NOT NULL CHECK (char_length(btrim(caption)) BETWEEN 1 AND 200),
    added_by uuid NOT NULL REFERENCES users(id),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX farm_demand_photos_demand ON farm_demand_photos(demand_id,created_at DESC);
