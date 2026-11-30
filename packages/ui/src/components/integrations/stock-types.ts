// Hand-typed mirror of docs/integrations/contracts.md §11.8 (WF-04 cross-system stock checks).
// stock-types.check.ts keeps each view assignable to its generated model.

export type StockResult =
  | "equal"
  | "within_threshold"
  | "discrepancy"
  | "stale"
  | "unit_unmapped"
  | "not_expected_equal"
  | "qty_unknown"

export type StockScopeView = {
  id: string
  odoo_location_ids: string[]
  netsuite_location_id: string
  expected_equal: boolean
  label: string
}

export type StockScopeInputView = Omit<StockScopeView, "id">

export type StockLineView = {
  item_label: string
  scope_label: string
  odoo_qty: string | null
  netsuite_qty: string | null
  diff: string | null
  odoo_fetched_at: string | null
  netsuite_fetched_at: string | null
  result: string
  reasons: string[]
  case_id: string | null
}

export type StockCheckView = {
  id: string
  pair_id: string
  definition: string
  status: string
  error_category: string | null
  freshness_minutes: number
  counts: { [result: string]: number }
  created_at: string
  lines?: StockLineView[]
}
