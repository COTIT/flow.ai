// Compile-time only (tsc): the view type stays assignable to the generated API model.
import type { ReplenishProposal } from "@verzo/api-client/model"

import type { ReplenishProposalView } from "./replenishment-types"

type Fits<View, Model> = View extends Model ? true : never
export const fits: [Fits<ReplenishProposalView, ReplenishProposal>] = [true]
