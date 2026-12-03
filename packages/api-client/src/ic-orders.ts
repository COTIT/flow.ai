"use client"

import {
  workflowsIcOrdersList,
  workflowsIcOrdersScan,
  workflowsIcOrdersSubmit,
} from "./generated/workflows/workflows"
import { useIcScreen, type IcRoutes } from "./ic-bills"

/**
 * Intercompany orders (WF-16, contracts §16.11): a buyer's confirmed purchase order proposes one
 * draft sales order in the seller entity. Same screen state as WF-13 bills; amounts come from the
 * API (SQL).
 */

const ORDERS: IcRoutes = {
  root: "ic-orders",
  workflowKey: "wf16_ic_order",
  list: workflowsIcOrdersList,
  scan: workflowsIcOrdersScan,
  submit: workflowsIcOrdersSubmit,
}

/** The intercompany orders screen (Office): filter, scan, submit. */
export function useIcOrdersScreen<T>() {
  return useIcScreen<T>(ORDERS)
}
