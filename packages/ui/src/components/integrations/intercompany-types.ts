// Hand-typed mirror of docs/integrations/contracts.md §16.4 / §16.11 (WF-09 intercompany).
// intercompany-types.check.ts keeps each view assignable to its generated model.

export type Translate = ((
  key: string,
  values?: Record<string, string>
) => string) & {
  has?: (key: string) => boolean
}

export type EntityView = {
  id: string
  connection_id: string
  provider: string
  scope_ref: string
  legal_name: string
  functional_currency_ref: string
  status: string
}

export type CounterpartyView = {
  id: string
  counterparty_entity_id: string
  partner_ext_id: string
  receivable_account_ref: string | null
  payable_account_ref: string | null
}

export type GroupRunSourceView = {
  entity_id: string
  entity_label: string
  status: string
  reason: string | null
  as_of: string | null
}

export type IcReconNetView = {
  currency_ref: string
  side_a: string
  side_b: string
  difference: string
}

export type IcReconLineView = {
  side: string
  record_id: string
  ext_id: string
  label: string | null
  doc_date: string | null
  currency_ref: string
  amount: string
  ref: string | null
  result: string
  match_no: number | null
  case_id: string | null
}

export type IcReconRunView = {
  group_run_id: string
  status: string
  entity_id: string
  counterparty_entity_id: string
  period_end: string
  window_days: number
  sources: GroupRunSourceView[]
  net: IcReconNetView[]
  counts: {
    matched: number
    timing: number
    unmatched: number
    currency_differs: number
    unverifiable: number
  }
  lines: IcReconLineView[]
}

export type IcReconSummaryView = {
  group_run_id: string
  status: string
  entity_id: string
  counterparty_entity_id: string
  period_end: string
  created_at: string
}
