-- Populated only by a trusted operator after checking the staff member's Google subject.
ALTER TABLE users ADD COLUMN google_subject text UNIQUE
    CHECK (length(google_subject) BETWEEN 1 AND 255 AND google_subject = btrim(google_subject));

CREATE TABLE farm_google_challenges (
    nonce_hash bytea PRIMARY KEY CHECK (octet_length(nonce_hash) = 32),
    expires_at timestamptz NOT NULL DEFAULT now() + interval '5 minutes'
);
CREATE INDEX farm_google_challenges_expiry ON farm_google_challenges (expires_at);
