// Compile-time only (tsc): each view type stays assignable to the generated API model.
import type {
  FxRatesRun,
  FxRatesRunSummary,
  FxTolerance,
  FxTolerancesInput,
} from "@verzo/api-client/model"

import type {
  FxRatesRunView,
  FxRatesSummaryView,
  FxTolerancesInputView,
  FxToleranceView,
} from "./fx-rates-types"

type Fits<View, Model> = View extends Model ? true : never
export const fits: [
  Fits<FxRatesRunView, FxRatesRun>,
  Fits<FxRatesSummaryView, FxRatesRunSummary>,
  Fits<FxToleranceView, FxTolerance>,
  Fits<FxTolerancesInputView, FxTolerancesInput>,
] = [true, true, true, true]
