// Hand-typed mirror of docs/integrations/contracts.md §16.11 (WF-22 ReturnProposal).
// customer-returns-types.check.ts keeps the views assignable to the generated models.

export type ReturnEntityView = {
  id: string
  legal_name: string
  provider: string
  status: string
}

export type ReturnLineView = {
  invoice_line_ext_id: string
  item: { source_id: string | null; label?: string | null }
  qty: string
  invoiced_qty: string | null
  amount: string
}

export type ReturnStepView = {
  step: string
  entity_id: string
  entity_label: string
  provider: string
  status: string
  gate: { id?: string | null; passed: boolean }
  execution: {
    status: string
    reason?: string | null
    error_message?: string | null
  } | null
  result_ext_id: string | null
}

export type ReturnProposalView = {
  id: string
  sale_entity_id: string
  sale_entity_label: string
  stock_entity_id: string
  stock_entity_label: string
  invoice_label: string
  lines: ReturnLineView[]
  currency_ref: string
  amount: string
  status: string
  blocked_reasons: { code: string; entity?: string | null }[]
  approval_request_id: string | null
  steps: ReturnStepView[]
  created_at: string
}

export type { Translate } from "./matching-types"
