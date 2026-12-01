// Compile-time only (tsc): each view type stays assignable to the generated API model.
import type {
  CreditExposure,
  CreditLimit,
  CreditLine,
} from "@verzo/api-client/model"

import type {
  CreditExposureView,
  CreditLimitView,
  CreditLineView,
} from "./credit-exposure-types"

type Fits<View, Model> = View extends Model ? true : never
export const fits: [
  Fits<CreditLimitView, CreditLimit>,
  Fits<CreditExposureView, CreditExposure>,
  Fits<CreditLineView, CreditLine>,
] = [true, true, true]
