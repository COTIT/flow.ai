// Hand-typed mirror of docs/integrations/contracts.md §11.6 (WF-02 PO, receipt and bill matching).
// matching-types.check.ts keeps each view assignable to its generated model.

export type MatchResult =
  | "matched"
  | "within_tolerance"
  | "awaiting_receipt"
  | "awaiting_bill"
  | "mismatch"
  | "unverifiable"

export type MatchSummaryView = {
  po_ref: string
  pair_id: string
  po_name: string | null
  currency_ref: string
  worst_result: string
  open_cases: number
  as_of: string
  run_id: string
}

export type MatchSourceView = {
  record_id: string
  kind: string
  ext_id: string
  label: string
}

export type MatchLineView = {
  po_line_ref: string
  product_label: string | null
  uom_label: string | null
  control: string
  ordered_qty: string
  received_qty: string
  billed_qty: string
  ordered_amount: string | null
  billed_amount: string | null
  draft_billed: boolean
  result: string
  reasons: string[]
  sources: MatchSourceView[]
}

export type MatchDetailView = MatchSummaryView & {
  lines: MatchLineView[]
  payment_state: string | null
}

export type ReviewCaseView = {
  id: string
  workflow_key: string
  pair_id: string | null
  group_run_id: string | null
  entity_id: string | null
  subject_ref: string
  reason: string
  status: string
  read_run_id: string
  as_of: string
  evidence: { [key: string]: unknown }
  decisions: {
    decision: string
    actor_kind: string
    actor: { user_id: string; name: string } | null
    reason: string | null
    created_at: string
  }[]
  created_at: string
  updated_at: string
  /** What the case is about in words (PO · product, or place · item). */
  title: string | null
}

export type Translate = {
  (key: string, values?: Record<string, string | number>): string
  has?(key: string): boolean
}
