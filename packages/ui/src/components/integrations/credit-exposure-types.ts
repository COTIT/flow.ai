// Hand-typed mirror of docs/integrations/contracts.md §16.11 (WF-17 group credit exposure).
// credit-exposure-types.check.ts keeps each view assignable to its generated model.

import type { GroupRunSourceView } from "./intercompany-types"

export type { Translate } from "./intercompany-types"
export type { PartyView } from "./customer-view-types"

export type CreditLimitView = {
  currency_ref: string
  limit_minor: number
  currency_decimals: number
}

export type CreditEntityView = {
  entity_id: string
  open_invoices: string
  open_orders: string
  fresh: boolean
  erp_limit: string | null
}

export type CreditCurrencyView = {
  currency_ref: string
  limit_minor: number | null
  decimals: number
  exposure: string
  over: boolean | null
  entities: CreditEntityView[]
}

export type CreditExposureView = {
  group_run_id: string
  status: string
  party_id: string
  sources: GroupRunSourceView[]
  per_currency: CreditCurrencyView[]
}

/** The credit line of a WF-08 dispatch check. */
export type CreditLineView = {
  party_id: string
  state: string
  group_run_id: string | null
  per_currency: CreditCurrencyView[]
}
