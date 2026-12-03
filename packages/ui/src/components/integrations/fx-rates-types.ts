// Hand-typed mirror of docs/integrations/contracts.md §16.11 (WF-21 exchange-rate check).
// fx-rates-types.check.ts keeps each view assignable to its generated model.

import type { GroupRunSourceView } from "./intercompany-types"

export type { Translate } from "./intercompany-types"

export type FxToleranceView = {
  base_ref: string
  quote_ref: string
  tolerance_pct: string
}

export type FxEntityRateView = {
  entity_id: string
  rate: string | null
  state: string
}

export type FxRatePairView = {
  base_ref: string
  quote_ref: string
  spread_pct: string | null
  state: string
  rates: FxEntityRateView[]
  case_id: string | null
}

export type FxRatesRunView = {
  group_run_id: string
  status: string
  rate_date: string
  sources: GroupRunSourceView[]
  pairs: FxRatePairView[]
}

export type FxRatesSummaryView = {
  group_run_id: string
  status: string
  rate_date: string
  differs: number
  created_at: string
}

/** The save body: every tolerance, full replace. */
export type FxTolerancesInputView = {
  tolerances: FxToleranceView[]
}
