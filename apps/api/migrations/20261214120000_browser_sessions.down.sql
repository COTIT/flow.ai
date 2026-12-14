DROP TABLE browser_codes;
DELETE FROM access_tokens WHERE browser_client IS NOT NULL;
ALTER TABLE access_tokens DROP COLUMN browser_root_id, DROP COLUMN browser_client;
