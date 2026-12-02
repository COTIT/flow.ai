// Compile-time only (tsc): each view type stays assignable to the generated API model.
import type {
  InTransitRule,
  InTransitRun,
  InTransitRunSummary,
} from "@verzo/api-client/model"

import type {
  InTransitRuleView,
  InTransitRunView,
  InTransitSummaryView,
} from "./in-transit-types"

type Fits<View, Model> = View extends Model ? true : never
export const fits: [
  Fits<InTransitRuleView, InTransitRule>,
  Fits<InTransitRunView, InTransitRun>,
  Fits<InTransitSummaryView, InTransitRunSummary>,
] = [true, true, true]
