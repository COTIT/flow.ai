DROP TABLE farm_survey_incentive_caps;
ALTER TABLE farm_surveys
    DROP CONSTRAINT farm_surveys_delete_drafts_only,
    DROP COLUMN deleted_at,
    DROP COLUMN revision;
