// Hand-typed mirror of docs/integrations/contracts.md §11.10 (WF-06 replenishment proposals).
// replenishment-types.check.ts keeps the view assignable to its generated model.

import type { ExecutionView } from "../business-approvals/types"

export type ProposalStatus =
  | "draft"
  | "blocked"
  | "pending_approval"
  | "approved"
  | "rejected"
  | "executing"
  | "done"
  | "superseded"
  | "failed"

export type ReplenishProposalView = {
  id: string
  pair_id: string
  status: string
  blocked_reasons: string[]
  source_provider: string
  product_label: string
  location_label: string
  supplier_label: string | null
  qty: string
  uom_label: string
  unit_price: string | null
  currency_ref: string | null
  est_cost: string | null
  rationale: {
    min: string | null
    max: string | null
    forecast: string | null
    in_progress: string | null
    qty_to_order: string | null
  }
  netsuite_on_order: string | null
  acknowledged_reason: string | null
  as_of: string | null
  approval_request_id: string | null
  execution: ExecutionView | null
  result_rfq_ref: string | null
  created_at: string
  updated_at: string
}

export type PairOption = { id: string; label: string; source?: string }

export type { Translate } from "./matching-types"
