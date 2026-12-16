-- Requests do not edit survey answers or change a household's voucher.
CREATE TABLE farm_survey_correction_requests (
    response_id uuid PRIMARY KEY REFERENCES farm_survey_responses (id) ON DELETE CASCADE,
    requested_by uuid NOT NULL REFERENCES users (id),
    requested_at timestamptz NOT NULL DEFAULT now(),
    reason text NOT NULL CHECK (char_length(btrim(reason)) BETWEEN 1 AND 1000)
);
