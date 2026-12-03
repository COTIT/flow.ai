// Hand-typed mirror of docs/integrations/contracts.md §16.11 (WF-15 ItemProposal).
// item-onboarding-types.check.ts keeps the views assignable to the generated models.

export type ItemEntityView = {
  id: string
  legal_name: string
  provider: string
  status: string
}

export type ItemTargetView = {
  entity_id: string
  entity_label: string
  provider: string
  fields: { [key: string]: unknown }
  status: string
  blocked_reasons: { code: string; entity?: string | null }[]
  gate: { id?: string | null; passed: boolean }
  execution?: {
    status: string
    reason?: string | null
    error_message?: string | null
  } | null
  result_ext_id?: string | null
}

export type ItemProposalView = {
  id: string
  label: string
  status: string
  approval_request_id?: string | null
  targets: ItemTargetView[]
  created_at: string
}

export type { Translate } from "./matching-types"
