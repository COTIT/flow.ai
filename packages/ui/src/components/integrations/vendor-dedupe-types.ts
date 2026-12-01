// Hand-typed mirror of docs/integrations/contracts.md §16.11 (WF-14 group vendor dedupe).
// vendor-dedupe-types.check.ts keeps each view assignable to its generated model.

import type { GroupRunSourceView } from "./intercompany-types"

export type { Translate } from "./intercompany-types"
export type { PartyLinkView, PartyView } from "./customer-view-types"

export type VendorDedupeBillView = {
  entity_id: string
  record_id: string
  ext_id: string
  label: string
  state: string | null
}

export type VendorDedupeCandidateView = {
  vendor_party_id: string
  vendor_label: string
  normalized_ref: string
  currency_ref: string
  amount: string
  bills: VendorDedupeBillView[]
  case_id: string | null
}

export type VendorDedupeRunView = {
  group_run_id: string
  status: string
  sources: GroupRunSourceView[]
  suggested_links: number
  candidates: VendorDedupeCandidateView[]
}

export type VendorDedupeSummaryView = {
  group_run_id: string
  status: string
  candidates: number
  created_at: string
}
