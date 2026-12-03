// Hand-typed mirror of docs/integrations/contracts.md §16.11 `IcProposal` (WF-13).
// ic-bills-types.check.ts keeps the view assignable to its generated model.

import type { ExecutionView } from "../business-approvals/types"

export type IcStatus =
  | "draft"
  | "blocked"
  | "pending_approval"
  | "approved"
  | "executing"
  | "done"
  | "failed"
  | "rejected"
  | "superseded"

type Ref = {
  source_id: string | null
  target_id: string | null
  label?: string | null
}

export type IcLineView = {
  source_line_ext_id: string
  item: Ref
  uom: Ref
  account: Ref
  qty: string | null
  price_unit: string | null
  subtotal: string | null
}

export type IcProposalView = {
  id: string
  pair_id: string
  source_entity_id: string
  target_entity_id: string
  source_record_ext_id: string
  source_label: string | null
  target_provider: string
  status: string
  blocked_reasons: {
    code: string
    entity: string | null
    source_id: string | null
  }[]
  lines: IcLineView[]
  currency_ref: string
  amount: string
  gate: { id: string; passed: boolean }
  approval_request_id: string | null
  execution: ExecutionView | null
  result_ext_id: string | null
  as_of: string | null
  created_at: string
  updated_at: string
}

export type { Translate } from "./matching-types"
