// Compile-time only (tsc): each view type stays assignable to the generated API model.
import type {
  StockCheck,
  StockScope,
  StockScopeInput,
} from "@verzo/api-client/model"

import type {
  StockCheckView,
  StockScopeInputView,
  StockScopeView,
} from "./stock-types"

type Fits<View, Model> = View extends Model ? true : never
export const fits: [
  Fits<StockScopeView, StockScope>,
  Fits<StockScopeInputView, StockScopeInput>,
  Fits<StockCheckView, StockCheck>,
] = [true, true, true]
