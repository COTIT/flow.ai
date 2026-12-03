// Hand-typed mirror of docs/integrations/contracts.md §16.11 bank-change case evidence (WF-18).
// The case itself is matching-types' ReviewCaseView (checked against its generated model).

import type { ReviewCaseView } from "./matching-types"

export type { Translate } from "./matching-types"

export type BankCallbackView = {
  recorded_by: { user_id: string; name: string | null }
  called_at: string
  contact_name: string
  outcome: string
}

/** Last 4 characters only; never a full bank number. */
export type BankEvidenceView = {
  record_ids: string[]
  summary: string
  vendor_label?: string
  before_last4: string
  after_last4: string
  others: { entity_id: string; last4: string }[]
  callbacks: BankCallbackView[]
}

export type BankCaseView = Omit<ReviewCaseView, "evidence"> & {
  evidence: BankEvidenceView
}

export type BankEntityView = { id: string; legal_name: string }
