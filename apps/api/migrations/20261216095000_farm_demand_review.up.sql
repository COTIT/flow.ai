-- Per-workspace operating threshold. No implicit threshold is set for existing workspaces.
CREATE TABLE farm_demand_limits (
    workspace_id uuid PRIMARY KEY REFERENCES workspaces(id) ON DELETE CASCADE,
    quantity_kg numeric(12,2) NOT NULL CHECK (quantity_kg > 0),
    updated_by uuid NOT NULL REFERENCES users(id),
    updated_at timestamptz NOT NULL DEFAULT now()
);
ALTER TABLE farm_buyer_demands ADD COLUMN change_reason text,
  ADD COLUMN change_actor uuid REFERENCES users(id),
  ADD COLUMN quantity_confirmed boolean NOT NULL DEFAULT false;
