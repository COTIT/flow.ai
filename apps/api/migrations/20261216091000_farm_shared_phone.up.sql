-- Contact numbers may be shared. The unique login in users stays untouched.
CREATE INDEX farm_persons_contact_idx ON farm_persons (workspace_id, phone)
    WHERE deleted_at IS NULL AND phone IS NOT NULL;

CREATE TABLE farm_phone_reviews (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    village_id uuid NOT NULL,
    household_id uuid NOT NULL,
    phone text NOT NULL CHECK (phone ~ '^\+255[67][0-9]{8}$'),
    registered_by uuid NOT NULL REFERENCES users (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    decision text CHECK (decision IN ('approved', 'rejected')),
    reason text CHECK (char_length(btrim(reason)) BETWEEN 1 AND 500),
    reviewed_by uuid REFERENCES users (id),
    reviewed_at timestamptz,
    FOREIGN KEY (workspace_id, village_id, household_id)
        REFERENCES farm_households (workspace_id, village_id, id),
    UNIQUE (household_id, phone),
    CHECK (reviewed_by <> registered_by),
    CHECK (num_nonnulls(decision, reason, reviewed_by, reviewed_at) IN (0, 4))
);

CREATE TRIGGER farm_phone_reviews_audit AFTER INSERT OR UPDATE OR DELETE ON farm_phone_reviews
    FOR EACH ROW EXECUTE FUNCTION farm_write_audit();

-- A read-only inventory of duplicate contacts already in use. Exclude new
-- additional households so the first household never becomes a legacy duplicate.
CREATE VIEW farm_historical_shared_phones AS
WITH contacts AS (
    SELECT DISTINCT p.workspace_id, p.phone, m.household_id
    FROM farm_persons p JOIN farm_household_members m ON m.person_id = p.id
    JOIN farm_households h ON h.id = m.household_id AND h.deleted_at IS NULL
    WHERE p.deleted_at IS NULL AND p.phone IS NOT NULL AND NOT EXISTS (
        SELECT FROM farm_phone_reviews r WHERE r.household_id = m.household_id AND r.phone = p.phone
    )
)
SELECT workspace_id, phone, household_id FROM contacts
WHERE (workspace_id, phone) IN (
    SELECT workspace_id, phone FROM contacts GROUP BY workspace_id, phone HAVING count(*) > 1
);

-- Correction re-stamps captured_by, so the original registration comes from the audit.
CREATE FUNCTION farm_phone_reviewer_eligible(r farm_phone_reviews, actor uuid)
RETURNS boolean LANGUAGE sql STABLE AS $$
    SELECT actor <> r.registered_by
        AND NOT EXISTS (
            SELECT FROM farm_audit_log a
            WHERE a.workspace_id = r.workspace_id AND a.table_name = 'farm_households'
              AND a.record_id = r.household_id AND a.action = 'insert'
              AND (a.actor_id = actor OR a.after->>'captured_by' = actor::text)
        )
        AND NOT EXISTS (
            SELECT FROM farm_household_members m JOIN farm_persons p ON p.id = m.person_id
            WHERE m.household_id = r.household_id AND p.user_id = actor
        )
$$;
