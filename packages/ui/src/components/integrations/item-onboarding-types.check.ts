// Compile-time only (tsc): each generated API model stays assignable to the narrower view.
import type { Entity, ItemProposal } from "@verzo/api-client/model"

import type { ItemEntityView, ItemProposalView } from "./item-onboarding-types"

type Fits<Model, View> = Model extends View ? true : never
export const fits: [Fits<ItemProposal, ItemProposalView>, Fits<Entity, ItemEntityView>] = [
  true,
  true,
]
