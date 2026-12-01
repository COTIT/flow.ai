// Hand-typed mirror of docs/integrations/contracts.md §16.11 (WF-12 group close pack).
// close-pack-types.check.ts keeps each view assignable to its generated model.

import type { EntityAgeSource } from "./entity-age"

export type Translate = ((
  key: string,
  values?: Record<string, string>
) => string) & {
  has?: (key: string) => boolean
}

export type GroupAccountView = {
  id: string
  code: string
  name: string
  class: string
  active: boolean
}

export type ClosePackEntityView = {
  entity_id: string
  entity_label: string
  status: string
  as_of: string | null
  unmapped_accounts: string[]
}

export type ClosePackTotalView = {
  group_account_id: string | null
  code: string | null
  name: string | null
  currency_ref: string
  debit: string
  credit: string
}

export type ClosePackEliminationView = {
  ic_recon_run_id: string
  entity_id: string
  counterparty_entity_id: string
  currency_ref: string
  amount: string
}

export type ClosePackView = {
  id: string
  group_run_id: string
  period_end: string
  status: string
  run_status: string
  label: string
  sources: EntityAgeSource[]
  entities: ClosePackEntityView[]
  totals: ClosePackTotalView[]
  eliminations: ClosePackEliminationView[]
  open_ic_cases: number
}

export type GroupEntityView = {
  id: string
  legal_name: string
  status: string
}
