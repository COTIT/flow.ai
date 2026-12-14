-- PIN sessions are independent. Removing the browser login revokes all its register sessions.
ALTER TABLE till_sessions ADD COLUMN staff_root_id uuid REFERENCES access_tokens (id) ON DELETE CASCADE;
CREATE INDEX till_sessions_staff_root_idx ON till_sessions (staff_root_id) WHERE staff_root_id IS NOT NULL;
