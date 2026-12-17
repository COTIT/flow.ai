-- Run once in a dedicated PostgreSQL database as its owner. No business-table privileges.
BEGIN;
CREATE SCHEMA IF NOT EXISTS sayla_mcp;
CREATE TABLE IF NOT EXISTS sayla_mcp.grants (
  id text PRIMARY KEY, client text NOT NULL, resource text NOT NULL,
  actor uuid NOT NULL, workspace uuid NOT NULL, credential text NOT NULL,
  challenge text NOT NULL, offline boolean NOT NULL, code_hash text UNIQUE,
  access_hash text UNIQUE, refresh_hash text UNIQUE, access_until timestamptz,
  expires_at timestamptz NOT NULL DEFAULT now() + interval '90 seconds',
  window_start timestamptz NOT NULL DEFAULT now(), requests integer NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS grants_expiry ON sayla_mcp.grants(expires_at);
CREATE TABLE IF NOT EXISTS sayla_mcp.proposals (
  id text PRIMARY KEY, grant_id text NOT NULL REFERENCES sayla_mcp.grants ON DELETE CASCADE,
  payload text NOT NULL, expires_at timestamptz NOT NULL DEFAULT now() + interval '10 minutes',
  decided_at timestamptz, outcome text CHECK(outcome IN ('declined','submitted','saved','uncertain','failed'))
);
CREATE INDEX IF NOT EXISTS proposals_expiry ON sayla_mcp.proposals(expires_at);
CREATE INDEX IF NOT EXISTS proposals_grant ON sayla_mcp.proposals(grant_id);
REVOKE ALL ON SCHEMA sayla_mcp FROM PUBLIC;
REVOKE ALL ON ALL TABLES IN SCHEMA sayla_mcp FROM PUBLIC;
COMMIT;
