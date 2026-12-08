import { FLOW_CAPABILITIES, statusOf } from "@verzo/voice/lib/capabilities"

/** The hub's sections, each a list of workflow-screen capability ids, in reading order. */
export const HUB_SECTIONS = [
  {
    id: "orders",
    caps: [
      "ic_orders",
      "dispatch_plans",
      "goods_in_transit",
      "group_stock",
      "replenishment",
      "customer_returns",
    ],
  },
  {
    id: "finance",
    caps: [
      "ic_balances",
      "ic_bills",
      "fx_rates",
      "customer_credit",
      "bank_changes",
      "purchase_matching",
    ],
  },
  {
    id: "control",
    caps: [
      "vendor_duplicates",
      "item_onboarding",
      "access_review",
      "sync_incidents",
      "custom_workflows",
      "purchase_approvals",
    ],
  },
] as const

export type HubSection = { id: string; caps: string[] }

const BY_ID = new Map(FLOW_CAPABILITIES.map((c) => [c.id, c]))

/** Sections with only the tiles this role may use; a section left empty is dropped. */
export function hubSections(may: (right: string) => boolean): HubSection[] {
  return HUB_SECTIONS.map((s) => ({
    id: s.id,
    caps: s.caps.filter((id) => {
      const cap = BY_ID.get(id)
      return cap && statusOf(cap, may) !== "restricted"
    }),
  })).filter((s) => s.caps.length)
}

/** Which screen shows a review case of each workflow. */
const SCREEN_OF: Record<string, string> = {
  wf02_match: "purchase_matching",
  wf04_stock: "group_stock",
  wf06_replenish: "replenishment",
  wf08_dispatch: "dispatch_plans",
  wf09_ic_recon: "ic_balances",
  wf10_in_transit: "goods_in_transit",
  wf11_customer_view: "customer_credit",
  wf13_ic_bill: "ic_bills",
  wf14_vendor_dedupe: "vendor_duplicates",
  wf15_item_onboard: "item_onboarding",
  wf16_ic_order: "ic_orders",
  wf17_credit_exposure: "customer_credit",
  wf18_bank_change: "bank_changes",
  wf19_access_review: "access_review",
  wf21_fx_rates: "fx_rates",
  wf22_return: "customer_returns",
}

/** Open review cases per screen (a tally for display, not a business rule). */
export function waitingByScreen(cases: { workflow_key: string }[]) {
  const out: Record<string, number> = {}
  for (const c of cases) {
    const screen = SCREEN_OF[c.workflow_key]
    if (screen) out[screen] = (out[screen] ?? 0) + 1
  }
  return out
}
