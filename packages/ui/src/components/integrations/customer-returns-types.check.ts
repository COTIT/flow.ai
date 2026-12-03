// Compile-time only (tsc): each generated API model stays assignable to the narrower view.
import type { Entity, ReturnProposal } from "@verzo/api-client/model"

import type {
  ReturnEntityView,
  ReturnProposalView,
} from "./customer-returns-types"

type Fits<Model, View> = Model extends View ? true : never
export const fits: [
  Fits<ReturnProposal, ReturnProposalView>,
  Fits<Entity, ReturnEntityView>,
] = [true, true]
