// Hand-typed mirror of docs/integrations/contracts.md §16.11 (WF-20 group receivables).
// group-receivables-types.check.ts keeps each view assignable to its generated model.

import type { GroupRunSourceView } from "./intercompany-types"
import type { PartyView } from "./customer-view-types"

export type { Translate } from "./intercompany-types"
export type { PartyView } from "./customer-view-types"

export type GroupArPaymentView = {
  entity_id: string
  record_id: string
  ext_id: string
  label: string
  amount: string
  unapplied: string
  currency_ref: string
}

export type GroupArInvoiceView = {
  entity_id: string
  record_id: string
  ext_id: string
  label: string
  open: string
}

export type GroupArMatchView = {
  party_id: string
  party_label: string
  payment: GroupArPaymentView
  invoices: GroupArInvoiceView[]
  state: string
  case_id: string | null
}

export type GroupArRunView = {
  group_run_id: string
  status: string
  party_id: string | null
  as_of: string | null
  sources: GroupRunSourceView[]
  unapplied_label: string | null
  matches: GroupArMatchView[]
}

export type GroupArItemView = {
  entity_id: string
  ext_id: string
  label: string
  doc_date: string | null
  due_date: string | null
  open: string
  days: number
}

export type GroupArCurrencyView = {
  currency_ref: string
  buckets: { "0-30": string; "31-60": string; "61-90": string; "91+": string }
  total: string
  items: GroupArItemView[]
}

export type GroupArStatementView = {
  party: PartyView
  as_of: string
  group_run_id: string | null
  sources: GroupRunSourceView[]
  per_currency: GroupArCurrencyView[]
}
