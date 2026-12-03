// Compile-time only (tsc): the view type stays assignable to the generated API model.
import type { IcProposal } from "@verzo/api-client/model"

import type { IcProposalView } from "./ic-bills-types"

type Fits<View, Model> = View extends Model ? true : never
export const fits: [Fits<IcProposalView, IcProposal>] = [true]
