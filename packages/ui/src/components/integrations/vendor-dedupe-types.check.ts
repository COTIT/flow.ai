// Compile-time only (tsc): each view type stays assignable to the generated API model.
import type {
  VendorDedupeRun,
  VendorDedupeRunSummary,
} from "@verzo/api-client/model"

import type {
  VendorDedupeRunView,
  VendorDedupeSummaryView,
} from "./vendor-dedupe-types"

type Fits<View, Model> = View extends Model ? true : never
export const fits: [
  Fits<VendorDedupeRunView, VendorDedupeRun>,
  Fits<VendorDedupeSummaryView, VendorDedupeRunSummary>,
] = [true, true]
