// Hand-typed mirror of docs/integrations/contracts.md §14 (WF-08 order dispatch).
// dispatch-types.check.ts keeps each view assignable to its generated model.

import type { CreditLineView } from "./credit-exposure-types"

export type DispatchOption = "ship_all" | "split" | "wait"

export type DispatchSummaryView = {
  open_qty: string
  ship_now_qty: string
  backorder_qty: string
  expected_at: string | null
}

export type DispatchLineView = {
  product_label: string
  uom_label: string
  open_qty: string
  reserved_qty: string
  free_now_qty: string
  ship_now_qty: string
  backorder_qty: string
  expected_at: string | null
}

export type DispatchStepView = {
  step: string
  outcome: string | null
  sent_at: string | null
}

export type DispatchPlanView = {
  id: string
  pair_id: string
  order_ref: string
  order_name: string
  picking_name: string | null
  status: string
  blocked_reasons: string[]
  promised_at: string | null
  as_of: string | null
  tz: string
  options: string[]
  option: string | null
  summary: DispatchSummaryView
  approval_request_id: string | null
  execution: {
    id: string
    status: string
    reason: string | null
    error_detail: string | null
  } | null
  result: { [key: string]: unknown } | null
  /** WF-17 credit line of the order's customer; null when not a confirmed group customer. */
  credit: CreditLineView | null
  created_at: string
  updated_at: string
}

export type DispatchDetailView = DispatchPlanView & {
  lines?: DispatchLineView[]
  steps?: DispatchStepView[]
}

export type { Translate } from "./matching-types"
