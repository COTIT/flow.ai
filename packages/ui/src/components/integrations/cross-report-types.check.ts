// Compile-time only (tsc): each view type stays assignable to the generated API model.
import type { ReportRun, ReportTemplate } from "@verzo/api-client/model"

import type { CrossRunView, CrossTemplateView } from "./cross-report-types"

type Fits<View, Model> = View extends Model ? true : never
export const fits: [
  Fits<CrossRunView, ReportRun>,
  Fits<CrossTemplateView, ReportTemplate>,
] = [true, true]
