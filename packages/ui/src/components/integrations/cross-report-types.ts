// Hand-typed mirror of docs/integrations/contracts.md §11.9 (WF-05 cross-ERP reports).
// cross-report-types.check.ts keeps each view assignable to its generated model.

export type MatchState = "matched" | "unmatched" | "ambiguous"
export type RunStatus =
  "queued" | "running" | "succeeded" | "partial" | "failed"

export type CrossTemplateView = {
  key: "fulfilled_without_invoice" | "rfq_vs_po" | "shipped_not_invoiced"
  title: string
  params: string[]
}

export type CrossTotalView = {
  currency_ref: string | null
  match_state: MatchState
  amount: string | null
  count: number
}

export type CrossRecordRef = {
  record_id: string
  kind: string
  ext_id: string
  label: string
}

export type CrossRowView = {
  left: CrossRecordRef & { doc_date: string | null; event_at: string | null }
  right: CrossRecordRef[]
  match_state: MatchState
  currency_ref: string | null
  amount: string | null
}

export type CrossRunView = {
  id: string
  template_key: CrossTemplateView["key"]
  pair_id: string
  status: RunStatus
  partial_reason: "row_ceiling" | "page_limit" | null
  error_category: string | null
  tz: string
  date_from: string
  date_to: string
  as_of: string | null
  totals: CrossTotalView[]
  counts: Record<MatchState, number>
  rows: CrossRowView[]
}

export type Translate = {
  (key: string, values?: Record<string, string | number>): string
  has?(key: string): boolean
}
