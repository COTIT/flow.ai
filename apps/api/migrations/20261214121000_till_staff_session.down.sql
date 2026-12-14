-- Never turn a browser session into an independent PIN session on rollback.
DELETE FROM till_sessions WHERE staff_root_id IS NOT NULL;
ALTER TABLE till_sessions DROP COLUMN staff_root_id;
