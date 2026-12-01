// Hand-typed mirror of docs/integrations/contracts.md §16.11 (WF-11 customer view, Y2 parties).
// customer-view-types.check.ts keeps each view assignable to its generated model.

import type { GroupRunSourceView } from "./intercompany-types"

export type { Translate } from "./intercompany-types"

export type PartyLinkView = {
  id: string
  entity_id: string
  entity_label: string
  ext_id: string
  match_basis: string
  status: string
  decided_by: { user_id: string; name: string } | null
  decided_at: string | null
}

export type PartyView = {
  id: string
  kind: string
  label: string
  links: PartyLinkView[]
}

export type CustomerViewTotalView = {
  entity_id: string
  currency_ref: string | null
  kind: string
  amount: string | null
  count: number
}

export type CustomerViewLineView = {
  entity_id: string
  kind: string
  record_id: string
  ext_id: string
  label: string
  doc_date: string | null
  state: string | null
  currency_ref: string | null
  amount: string | null
  link: string | null
}

export type CustomerViewRunView = {
  group_run_id: string
  status: string
  party: PartyView
  date_from: string
  date_to: string
  sources: GroupRunSourceView[]
  totals: CustomerViewTotalView[]
  timeline: CustomerViewLineView[]
}

export type CustomerViewSummaryView = {
  group_run_id: string
  status: string
  party_id: string
  party_label: string
  date_from: string
  date_to: string
  created_at: string
}
