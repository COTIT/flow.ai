-- Currency rows stay: documents may already be priced in them.
DROP TRIGGER farm_memberships_first_tzs ON farm_memberships;
DROP FUNCTION farm_memberships_first_tzs();
DROP FUNCTION farm_tzs_default(uuid);
