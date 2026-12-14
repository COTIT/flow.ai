-- One challenge per account. Never persist the code or the destination number here.
CREATE TABLE farm_login_otp (
    user_id uuid PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    nonce uuid NOT NULL,
    digest bytea NOT NULL CHECK (octet_length(digest) = 32),
    expires_at timestamptz NOT NULL,
    sent_at timestamptz NOT NULL DEFAULT now(),
    window_start timestamptz NOT NULL DEFAULT now(),
    requests smallint NOT NULL DEFAULT 1 CHECK (requests BETWEEN 1 AND 3),
    attempts smallint NOT NULL DEFAULT 0 CHECK (attempts BETWEEN 0 AND 5)
);
