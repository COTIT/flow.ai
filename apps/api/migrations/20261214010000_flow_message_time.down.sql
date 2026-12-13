-- Refuse a downgrade that would lose a known failure or misreport it as sent.
ALTER TABLE assistant_conversation_turns
    DROP COLUMN sent_at,
    DROP CONSTRAINT assistant_conversation_turns_status_check,
    ADD CONSTRAINT assistant_conversation_turns_status_check
        CHECK (status IN ('queued', 'sent_unconfirmed', 'complete'));
