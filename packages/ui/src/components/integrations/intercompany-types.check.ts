// Compile-time only (tsc): each view type stays assignable to the generated API model.
import type {
  Counterparty,
  Entity,
  IcReconRun,
  IcReconRunSummary,
} from "@verzo/api-client/model"

import type {
  CounterpartyView,
  EntityView,
  IcReconRunView,
  IcReconSummaryView,
} from "./intercompany-types"

type Fits<View, Model> = View extends Model ? true : never
export const fits: [
  Fits<EntityView, Entity>,
  Fits<CounterpartyView, Counterparty>,
  Fits<IcReconRunView, IcReconRun>,
  Fits<IcReconSummaryView, IcReconRunSummary>,
] = [true, true, true, true]
