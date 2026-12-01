// Compile-time only (tsc): each view type stays assignable to the generated API model.
import type {
  WorkflowDefinition,
  WorkflowRun,
  WorkflowTestRun,
} from "@verzo/api-client/model"

import type {
  TestRunView,
  WorkflowDefinitionView,
  WorkflowRunView,
} from "./workflows-types"

type Fits<View, Model> = View extends Model ? true : never
export const fits: [
  Fits<WorkflowDefinitionView, WorkflowDefinition>,
  Fits<WorkflowRunView, WorkflowRun>,
  Fits<TestRunView, WorkflowTestRun>,
] = [true, true, true]
