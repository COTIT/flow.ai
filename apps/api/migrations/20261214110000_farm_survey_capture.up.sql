ALTER TABLE farm_survey_questions
    DROP CONSTRAINT farm_survey_questions_kind_check,
    ADD CONSTRAINT farm_survey_questions_kind_check CHECK (kind IN
        ('single_choice', 'multi_choice', 'number', 'text', 'yes_no', 'photo', 'location', 'date')),
    ADD CONSTRAINT farm_survey_questions_optional_photo CHECK (kind <> 'photo' OR NOT required),
    ADD COLUMN show_if jsonb CHECK (jsonb_typeof(show_if) = 'object');

-- person_id remains the respondent. captured_by records the officer attesting to consent.
ALTER TABLE farm_survey_responses
    ADD COLUMN assisted_consent_at timestamptz CHECK (assisted_consent_at IS NULL OR captured_by IS NOT NULL);
