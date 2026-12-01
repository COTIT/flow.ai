// Compile-time only (tsc): each view type stays assignable to the generated API model.
import type {
  CustomerView,
  CustomerViewRunSummary,
  Party,
} from "@verzo/api-client/model"

import type {
  CustomerViewRunView,
  CustomerViewSummaryView,
  PartyView,
} from "./customer-view-types"

type Fits<View, Model> = View extends Model ? true : never
export const fits: [
  Fits<PartyView, Party>,
  Fits<CustomerViewRunView, CustomerView>,
  Fits<CustomerViewSummaryView, CustomerViewRunSummary>,
] = [true, true, true]
