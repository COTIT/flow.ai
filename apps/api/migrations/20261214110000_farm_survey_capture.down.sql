-- Refuse rollback if it would erase active conditions or consent evidence.
DO $$
BEGIN
    IF EXISTS (SELECT FROM farm_survey_responses WHERE assisted_consent_at IS NOT NULL)
        OR EXISTS (SELECT FROM farm_survey_questions WHERE show_if IS NOT NULL) THEN
        RAISE EXCEPTION 'survey capture data must be preserved before rollback';
    END IF;
END
$$;

ALTER TABLE farm_survey_questions
    DROP COLUMN show_if,
    DROP CONSTRAINT farm_survey_questions_optional_photo,
    DROP CONSTRAINT farm_survey_questions_kind_check,
    ADD CONSTRAINT farm_survey_questions_kind_check CHECK (kind IN
        ('single_choice', 'multi_choice', 'number', 'text', 'yes_no'));
ALTER TABLE farm_survey_responses DROP COLUMN assisted_consent_at;
