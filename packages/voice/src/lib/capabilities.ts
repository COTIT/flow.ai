/**
 * What the voice assistant offers to do, curated: start-screen chips, the follow-up chip and the
 * "What can you do?" answer all come from here. Text lives in `voice.capabilities.<id>`.
 * Every op must be executable in the voice catalog (capabilities.test.ts enforces it).
 * Enable after merge: attention_summary (general, priority 1), users_remove, invite with team,
 * overdue invoice filter.
 */
export type CapabilityModule =
  | "invoices"
  | "orders"
  | "products"
  | "stock"
  | "till"
  | "settings"
  | "integrations"

export type Capability = {
  id: string
  /** Operations the capability runs; the member needs the rights of all of them. */
  ops: string[]
  module: CapabilityModule
  /** 1 = most valuable. */
  priority: 1 | 2 | 3
  /** Completed operations after which this is the one follow-up suggestion. */
  after?: string[]
}

export const CAPABILITIES: Capability[] = [
  {
    id: "open_invoices",
    ops: ["invoices_list"],
    module: "invoices",
    priority: 1,
  },
  {
    id: "email_invoice",
    ops: ["invoices_send"],
    module: "invoices",
    priority: 1,
    after: ["invoices_get", "orders_invoice"],
  },
  {
    id: "resend_invoice",
    ops: ["invoices_resend"],
    module: "invoices",
    priority: 2,
  },
  {
    id: "record_payment",
    ops: ["invoice_payments_create"],
    module: "invoices",
    priority: 2,
  },
  { id: "create_order", ops: ["orders_create"], module: "orders", priority: 1 },
  {
    id: "weekly_sales",
    ops: ["orders_sales_summary"],
    module: "orders",
    priority: 1,
  },
  { id: "todays_orders", ops: ["orders_list"], module: "orders", priority: 2 },
  {
    id: "invoice_order",
    ops: ["orders_invoice"],
    module: "orders",
    priority: 2,
    after: ["orders_get"],
  },
  {
    id: "change_price",
    ops: ["products_update"],
    module: "products",
    priority: 1,
    after: ["products_get"],
  },
  {
    id: "find_product",
    ops: ["products_list"],
    module: "products",
    priority: 2,
  },
  { id: "check_stock", ops: ["stock_list"], module: "stock", priority: 1 },
  { id: "below_zero", ops: ["stock_negative"], module: "stock", priority: 2 },
  {
    id: "add_stock",
    ops: ["stock_mutate"],
    module: "stock",
    priority: 2,
    after: ["stock_list", "stock_negative"],
  },
  { id: "till_sales", ops: ["till_sales_list"], module: "till", priority: 2 },
  {
    id: "invite_colleague",
    ops: ["invites_send"],
    module: "settings",
    priority: 2,
    after: ["users_list"],
  },
  { id: "team_members", ops: ["users_list"], module: "settings", priority: 3 },
  // Odoo and NetSuite checks (WF-02..04): only members with integration.view hear these.
  {
    id: "review_differences",
    ops: ["review_cases_list"],
    module: "integrations",
    priority: 3,
  },
  {
    id: "sync_problems",
    ops: ["workflows_incidents_list"],
    module: "integrations",
    priority: 3,
  },
  {
    id: "stock_differences",
    ops: ["workflows_stock_checks_list"],
    module: "integrations",
    priority: 3,
  },
]

/** A curated entry the catalog can run, with the rights its operations need. */
export type Available = Omit<Capability, "ops"> & {
  rights: { allOf: string[]; anyOf: string[] }
}

const MODULES = new Set(CAPABILITIES.map((c) => c.module))

/** The module of the office page the assistant was opened from; only known modules. */
export function moduleFor(path?: string | null): CapabilityModule | undefined {
  const segment = path?.match(/^\/([a-z]+)(?:[/?]|$)/)?.[1]
  return MODULES.has(segment as CapabilityModule)
    ? (segment as CapabilityModule)
    : undefined
}

/** Entries the member may use; `may` is useRights().may (admins may all). */
export const allowedFor = (
  list: Available[],
  may: (right: string) => boolean
) =>
  list.filter(
    (c) =>
      c.rights.allOf.every(may) &&
      (!c.rights.anyOf.length || c.rights.anyOf.some(may))
  )

/** By priority, each priority rotated by `day` so returning users see others. */
export function rotated(list: Available[], day: number) {
  return ([1, 2, 3] as const).flatMap((priority) => {
    const group = list.filter((c) => c.priority === priority)
    const n = group.length ? day % group.length : 0
    return [...group.slice(n), ...group.slice(0, n)]
  })
}

/** Current page's capabilities first, then one per other module, then the rest. */
export function pickSuggestions(
  list: Available[],
  module: CapabilityModule | undefined,
  day: number,
  count = 4
) {
  const ordered = rotated(list, day)
  const seen = new Set<string>([module ?? ""])
  const spread = ordered.filter(
    (c) => !seen.has(c.module) && Boolean(seen.add(c.module))
  )
  const local = ordered.filter((c) => c.module === module)
  return [...new Set([...local, ...spread, ...ordered])].slice(0, count)
}

/** The one follow-up after a completed operation, from the fixed `after` mapping. */
export const followUpFor = (list: Available[], operationId?: string) =>
  operationId ? list.find((c) => c.after?.includes(operationId)) : undefined

// ---------------------------------------------------------------------------------------------
// Verzo Flow discovery registry (pills, explorer, next actions). Office's list above is separate
// so Office chips stay as they are. `rights` and `write` are copied from the voice tool catalog;
// capabilities.catalog.test.ts proves they match, so nothing here is invented.

export type FlowGroup = "understand" | "operate" | "automate" | "create"
export type SceneKey =
  | "home"
  | "pulse"
  | "stock"
  | "orders"
  | "sales"
  | "noticed"
  | "routines"
  | "studio"
  | "explore"

export type FlowCapability = {
  /** Stable key for pills and texts (`discovery.capabilities.<id>`). */
  id: string
  group: FlowGroup
  /** Catalog operations it uses; empty only when planned (and for the explorer itself). */
  ops: string[]
  /** Union of the operations' required rights (authorization.allOf). */
  rights: string[]
  /** Any of the operations writes. */
  write: boolean
  /** `href`: open that screen directly (no AI). `prompt`: an instruction for Verzo. */
  entry: { href: string } | { prompt: true }
  /** Scenes where it is a contextual suggestion. */
  scenes: SceneKey[]
  /** Flow noticed kind that makes it relevant. */
  attention?: string
  /** Completed operations after which it is offered as a next action. */
  after?: string[]
  planned?: true
}

const STOCK_DONE = ["stock_set_levels", "stock_mutate"]

/** A group workflow screen, opened by its address and gated by the list it reads. */
const screen = (
  id: string,
  href: string,
  op: string,
  rights: string[]
): FlowCapability => ({
  id,
  group: "operate",
  ops: [op],
  rights,
  write: false,
  entry: { href },
  scenes: [],
})

export const FLOW_CAPABILITIES: FlowCapability[] = [
  // Understand
  {
    id: "morning_briefing",
    group: "understand",
    ops: ["attention_priorities"],
    rights: [],
    write: false,
    entry: { href: "/scenes/pulse" },
    scenes: ["home", "noticed"],
  },
  {
    id: "review_alerts",
    group: "understand",
    ops: ["attention_priorities"],
    rights: [],
    write: false,
    entry: { href: "/scenes/noticed" },
    scenes: ["home", "pulse", "stock", "orders"],
  },
  {
    id: "sales_perspective",
    group: "understand",
    ops: ["orders_sales_daily"],
    rights: ["order.list"],
    write: false,
    entry: { href: "/scenes/sales" },
    scenes: ["pulse", "orders"],
  },
  {
    id: "weekly_sales",
    group: "understand",
    ops: ["orders_sales_summary"],
    rights: ["order.list"],
    write: false,
    entry: { prompt: true },
    scenes: ["sales"],
  },
  // Operate
  {
    id: "compare_sales_periods",
    group: "understand",
    ops: ["orders_sales_compare"],
    rights: ["order.list"],
    write: false,
    entry: { prompt: true },
    scenes: ["sales"],
    after: [
      "products_top_sellers",
      "orders_sales_summary",
      "orders_sales_daily",
    ],
  },
  {
    id: "sales_trend_followup",
    group: "understand",
    ops: ["orders_sales_daily"],
    rights: ["order.list"],
    write: false,
    entry: { prompt: true },
    scenes: ["sales"],
    after: ["products_top_sellers", "orders_sales_summary"],
  },
  {
    id: "review_low_stock",
    group: "operate",
    ops: ["stock_list"],
    rights: ["stock.list"],
    write: false,
    entry: { href: "/scenes/stock" },
    scenes: ["pulse", "noticed", "orders"],
    attention: "stock.below_minimum",
    after: [...STOCK_DONE, "products_update"],
  },
  {
    id: "pending_orders",
    group: "operate",
    ops: ["orders_list"],
    rights: ["order.list"],
    write: false,
    entry: { href: "/scenes/orders" },
    scenes: ["home", "pulse", "stock", "noticed"],
    attention: "orders.open",
    after: [...STOCK_DONE, "orders_create"],
  },
  // Odoo and NetSuite checks (WF-02..04): read by voice, decided on a review card.
  {
    id: "review_differences",
    group: "understand",
    ops: ["review_cases_list"],
    rights: ["integration.view"],
    write: false,
    entry: { prompt: true },
    scenes: ["noticed"],
  },
  {
    id: "sync_problems",
    group: "understand",
    ops: ["workflows_incidents_list"],
    rights: ["integration.view"],
    write: false,
    entry: { prompt: true },
    scenes: ["noticed"],
  },
  {
    id: "stock_differences",
    group: "understand",
    ops: ["workflows_stock_checks_list"],
    rights: ["integration.view"],
    write: false,
    entry: { prompt: true },
    scenes: ["stock"],
  },
  {
    id: "decide_difference",
    group: "operate",
    ops: ["review_cases_decide"],
    rights: ["integration.reconcile"],
    write: true,
    entry: { prompt: true },
    scenes: [],
    after: ["review_cases_list", "review_cases_get"],
  },
  {
    id: "adjust_stock",
    group: "operate",
    ops: ["stock_set_levels"],
    rights: ["stock.set_stock_levels"],
    write: true,
    entry: { prompt: true },
    scenes: ["stock"],
  },
  {
    // EasyPost: quote picks the cheapest rate that keeps the promise; the buy is a review card.
    id: "ship_order",
    group: "operate",
    ops: ["shipping_quote", "shipments_buy_label"],
    rights: ["shipment.create", "shipment.post"],
    write: true,
    entry: { prompt: true },
    scenes: ["orders"],
  },
  {
    id: "track_parcel",
    group: "operate",
    ops: ["shipments_list", "shipments_refresh_tracking"],
    rights: ["shipment.list", "shipment.get"],
    write: false,
    entry: { prompt: true },
    scenes: ["orders"],
  },
  {
    id: "change_price",
    group: "operate",
    ops: ["products_update"],
    rights: ["product.update"],
    write: true,
    entry: { prompt: true },
    scenes: [],
  },
  {
    id: "find_product",
    group: "operate",
    ops: ["products_list"],
    rights: ["product.list"],
    write: false,
    entry: { prompt: true },
    scenes: ["stock"],
    after: ["products_update"],
  },
  {
    id: "open_invoices",
    group: "operate",
    ops: ["invoices_list"],
    rights: ["invoice.list"],
    write: false,
    entry: { prompt: true },
    scenes: ["noticed"],
    attention: "invoices.overdue",
  },
  // Automate
  {
    id: "schedule_weekly_report",
    group: "automate",
    ops: ["scheduled_reports_create"],
    rights: [],
    write: true,
    entry: { prompt: true },
    scenes: ["pulse", "sales", "routines"],
  },
  {
    id: "my_routines",
    group: "automate",
    ops: ["scheduled_reports_list"],
    rights: [],
    write: false,
    entry: { href: "/scenes/routines" },
    scenes: [],
    after: ["scheduled_reports_create"],
  },
  {
    id: "conditional_monitoring",
    group: "automate",
    ops: [],
    rights: [],
    write: false,
    entry: { prompt: true },
    scenes: [],
    planned: true,
  },
  // Create & personalize
  {
    id: "arrange_flow",
    group: "create",
    ops: ["flow_scenes_list"],
    rights: [],
    write: false,
    entry: { href: "/#your-flow" },
    scenes: [],
    after: STOCK_DONE,
  },
  {
    id: "storefront_design",
    group: "create",
    ops: ["storefront_design_get"],
    rights: ["workspace_admin"],
    write: false,
    entry: { href: "/storefront" },
    scenes: [],
    after: ["storefront_design_edit"],
  },
  {
    id: "explore",
    group: "create",
    ops: [],
    rights: [],
    write: false,
    entry: { href: "/explore" },
    scenes: ["home"],
  },
  // Group workflow screens (WF-01..WF-22): each opens its screen directly; the list it reads
  // sets who sees it. The hub (/workflows) groups them.
  screen("ic_orders", "/integrations/ic-orders", "workflows_ic_orders_list", [
    "integration.view",
  ]),
  screen(
    "dispatch_plans",
    "/integrations/dispatch",
    "workflows_dispatch_list",
    ["integration.view"]
  ),
  screen(
    "goods_in_transit",
    "/integrations/in-transit",
    "workflows_in_transit_runs_list",
    ["integration.view"]
  ),
  screen("group_stock", "/integrations/stock", "workflows_stock_checks_list", [
    "integration.view",
  ]),
  screen(
    "replenishment",
    "/integrations/replenishment",
    "workflows_replenishment_list",
    ["integration.view"]
  ),
  screen(
    "customer_returns",
    "/integrations/returns",
    "workflows_returns_list",
    ["integration.view"]
  ),
  screen(
    "ic_balances",
    "/integrations/intercompany",
    "workflows_ic_recon_runs_list",
    ["integration.view"]
  ),
  screen("ic_bills", "/integrations/ic-bills", "workflows_ic_bills_list", [
    "integration.view",
  ]),
  screen("fx_rates", "/integrations/fx-rates", "workflows_fx_rates_runs_list", [
    "integration.view",
  ]),
  screen("customer_credit", "/integrations/credit", "group_parties_search", [
    "integration.view",
  ]),
  // Its list is refused without integration.reconcile (WF-18 cases), so it needs the call-back op.
  {
    ...screen(
      "bank_changes",
      "/integrations/bank-changes",
      "review_cases_list",
      ["integration.reconcile", "integration.view"]
    ),
    ops: ["review_cases_list", "review_cases_callbacks_create"],
    write: true,
  },
  screen(
    "purchase_matching",
    "/integrations/matching",
    "workflows_matches_list",
    ["integration.view"]
  ),
  screen(
    "vendor_duplicates",
    "/integrations/vendors",
    "workflows_vendor_dedupe_runs_list",
    ["integration.view"]
  ),
  screen(
    "item_onboarding",
    "/integrations/items",
    "workflows_item_onboarding_list",
    ["integration.view"]
  ),
  screen(
    "access_review",
    "/integrations/access",
    "workflows_access_review_runs_list",
    ["integration.manage"]
  ),
  screen(
    "sync_incidents",
    "/integrations/incidents",
    "workflows_incidents_list",
    ["integration.view"]
  ),
  screen("custom_workflows", "/integrations/workflows", "workflows_runs_list", [
    "integration.view",
  ]),
  screen(
    "purchase_approvals",
    "/approvals/purchases",
    "approvals_requests_list",
    []
  ),
]

export type FlowStatus = "available" | "approval" | "restricted" | "planned"

/** AVAILABLE · REQUIRES APPROVAL (every write asked of Verzo is reviewed) · RESTRICTED · PLANNED. */
export function statusOf(
  cap: FlowCapability,
  may: (right: string) => boolean
): FlowStatus {
  if (cap.planned) return "planned"
  if (!cap.rights.every(may)) return "restricted"
  return cap.write && "prompt" in cap.entry ? "approval" : "available"
}

const SCENES = new Set<string>([
  "pulse",
  "stock",
  "orders",
  "sales",
  "noticed",
  "routines",
])

/** The scene a Flow route shows; undefined elsewhere. */
export function sceneKey(pathname: string): SceneKey | undefined {
  const path = pathname.replace(/\/+$/, "") || "/"
  if (path === "/") return "home"
  if (path === "/explore") return "explore"
  if (path === "/storefront") return "studio"
  const scene = path.match(/^\/scenes\/([a-z_]+)$/)?.[1]
  return scene && SCENES.has(scene) ? (scene as SceneKey) : undefined
}
