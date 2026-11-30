// Compile-time only (tsc): each view type stays assignable to the generated API model.
import type {
  MatchDetail,
  MatchSummary,
  ReviewCase,
} from "@verzo/api-client/model"

import type {
  MatchDetailView,
  MatchSummaryView,
  ReviewCaseView,
} from "./matching-types"

type Fits<View, Model> = View extends Model ? true : never
export const fits: [
  Fits<MatchSummaryView, MatchSummary>,
  Fits<MatchDetailView, MatchDetail>,
  Fits<ReviewCaseView, ReviewCase>,
] = [true, true, true]
