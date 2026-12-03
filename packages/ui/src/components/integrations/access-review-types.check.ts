// Compile-time only (tsc): each view type stays assignable to the generated API model.
import type {
  AccessReviewRun,
  AccessReviewRunSummary,
  AccessRights,
  AccessRightsInput,
} from "@verzo/api-client/model"

import type {
  AccessReviewRunView,
  AccessReviewSummaryView,
  AccessRightsInputView,
  AccessRightsView,
} from "./access-review-types"

type Fits<View, Model> = View extends Model ? true : never
export const fits: [
  Fits<AccessReviewRunView, AccessReviewRun>,
  Fits<AccessReviewSummaryView, AccessReviewRunSummary>,
  Fits<AccessRightsView, AccessRights>,
  Fits<AccessRightsInputView, AccessRightsInput>,
] = [true, true, true, true]
