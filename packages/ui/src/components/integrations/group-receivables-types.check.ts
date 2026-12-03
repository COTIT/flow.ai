// Compile-time only (tsc): each view type stays assignable to the generated API model.
import type { GroupArRun, GroupArStatement } from "@verzo/api-client/model"

import type {
  GroupArRunView,
  GroupArStatementView,
} from "./group-receivables-types"

type Fits<View, Model> = View extends Model ? true : never
export const fits: [
  Fits<GroupArRunView, GroupArRun>,
  Fits<GroupArStatementView, GroupArStatement>,
] = [true, true]
