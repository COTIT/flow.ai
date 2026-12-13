ALTER TABLE assistant_conversation_turns
    ADD COLUMN sent_at timestamptz,
    DROP CONSTRAINT assistant_conversation_turns_status_check,
    ADD CONSTRAINT assistant_conversation_turns_status_check
        CHECK (status IN ('queued', 'sent_unconfirmed', 'failed', 'complete'));
