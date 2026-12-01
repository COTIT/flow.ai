// Compile-time only (tsc): each view type stays assignable to the generated API model.
import type { DispatchPlan } from "@verzo/api-client/model"

import type { DispatchDetailView, DispatchPlanView } from "./dispatch-types"

type Fits<View, Model> = View extends Model ? true : never
export const fits: [
  Fits<DispatchPlanView, DispatchPlan>,
  Fits<DispatchDetailView, DispatchPlan>,
] = [true, true]
