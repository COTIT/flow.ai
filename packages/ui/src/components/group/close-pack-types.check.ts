// Compile-time only (tsc): each view type stays assignable to the generated API model.
import type { ClosePack, Entity, GroupAccount } from "@verzo/api-client/model"

import type {
  ClosePackView,
  GroupAccountView,
  GroupEntityView,
} from "./close-pack-types"

type Fits<View, Model> = View extends Model ? true : never
type Reads<Model, View> = Model extends View ? true : never
export const fits: [
  Fits<ClosePackView, ClosePack>,
  Fits<GroupAccountView, GroupAccount>,
  Reads<Entity, GroupEntityView>,
] = [true, true, true]
