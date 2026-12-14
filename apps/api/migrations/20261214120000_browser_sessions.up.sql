-- A browser login is an Office token. Derived tokens keep their own stable
-- access_tokens.id for assistant reviews and die with the Office login.
ALTER TABLE access_tokens
    ADD COLUMN browser_client text,
    ADD COLUMN browser_root_id uuid REFERENCES access_tokens(id) ON DELETE CASCADE,
    ADD CONSTRAINT browser_client_root CHECK (
        (browser_root_id IS NULL AND (browser_client IS NULL OR browser_client = 'office'))
        OR (browser_root_id IS NOT NULL AND browser_client IS NOT NULL AND browser_client IN ('flow','field'))
    );
CREATE INDEX access_tokens_browser_root ON access_tokens(browser_root_id) WHERE browser_root_id IS NOT NULL;

CREATE TABLE browser_codes (
    code_hash bytea PRIMARY KEY CHECK (octet_length(code_hash) = 32),
    root_id uuid NOT NULL REFERENCES access_tokens(id) ON DELETE CASCADE,
    client text NOT NULL CHECK (client IN ('flow','field','till')),
    challenge text NOT NULL,
    workspace_id uuid NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    expires_at timestamptz NOT NULL DEFAULT now() + interval '60 seconds'
);
CREATE INDEX browser_codes_root ON browser_codes(root_id);
CREATE INDEX browser_codes_expiry ON browser_codes(expires_at);
