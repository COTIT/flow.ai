// Hand-typed mirror of docs/integrations/contracts.md §16.11 (WF-19 access review).
// access-review-types.check.ts keeps each view assignable to its generated model.

import type { GroupRunSourceView } from "./intercompany-types"

export type { Translate } from "./intercompany-types"
export type { PartyLinkView, PartyView } from "./customer-view-types"

export type AccessGrantRefView = {
  entity_id: string
  grant_ext_id: string
}

export type AccessRightView = {
  id: string
  label: string
  grants: AccessGrantRefView[]
}

export type AccessRuleView = {
  id: string
  right_a_id: string
  right_b_id: string
  label: string
}

export type AccessRightsView = {
  rights: AccessRightView[]
  rules: AccessRuleView[]
}

export type AccessReviewGrantView = {
  entity_id: string
  grant_ext_id: string
  user_ext_id: string
}

export type AccessReviewLineView = {
  person_party_id: string
  person_label: string
  rule_id: string
  rule_label: string
  grants: AccessReviewGrantView[]
  case_id: string | null
}

export type AccessReviewRunView = {
  group_run_id: string
  status: string
  sources: GroupRunSourceView[]
  ns_roles_label: string | null
  suggested_links: number
  lines: AccessReviewLineView[]
}

export type AccessReviewSummaryView = {
  group_run_id: string
  status: string
  conflicts: number
  created_at: string
}

/** The save body: rights by label, rules naming two rights by label. */
export type AccessRightsInputView = {
  rights: { label: string; grants: AccessGrantRefView[] }[]
  rules: { right_a: string; right_b: string; label: string }[]
}
