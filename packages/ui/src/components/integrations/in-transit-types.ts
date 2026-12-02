// Hand-typed mirror of docs/integrations/contracts.md §16.11 (WF-10 intercompany in-transit).
// in-transit-types.check.ts keeps each view assignable to its generated model.

import type { GroupRunSourceView } from "./intercompany-types"

export type { EntityView, Translate } from "./intercompany-types"

export type InTransitRuleView = {
  id: string
  entity_id: string
  counterparty_entity_id: string
  link_rule: string
  template: string | null
  window_days: number
}

export type InTransitCountsView = {
  open: number
  partly_received: number
  received: number
  over_received: number
  unlinked: number
  ambiguous: number
}

export type InTransitLineView = {
  entity_id: string
  counterparty_entity_id: string
  shipment_label: string
  item_label: string
  item_party_id: string | null
  shipped_on: string
  shipped_qty: string
  received_qty: string
  open_qty: string
  days_in_transit: number
  late: boolean
  state: string
  case_id: string | null
}

export type InTransitRunView = {
  group_run_id: string
  status: string
  as_of: string
  sources: GroupRunSourceView[]
  counts: InTransitCountsView
  lines: InTransitLineView[]
}

export type InTransitSummaryView = {
  group_run_id: string
  status: string
  as_of: string
  late: number
  created_at: string
}

/** One rule as the form edits it (no id; full replace). */
export type InTransitRuleInputView = {
  entity_id: string
  counterparty_entity_id: string
  link_rule: string
  template: string | null
  window_days: number
}
