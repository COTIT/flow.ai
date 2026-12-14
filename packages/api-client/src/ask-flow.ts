import { appOrigins, type StaffApp } from "./browser"

type Source = Exclude<StaffApp, "flow">
// Only these topic IDs can leave the source app. Never include raw paths,
// record identifiers, query strings or customer-supplied labels.
const topics: Record<Source, Record<string, string>> = {
  office: {
    "/settings/shipping": "shipping",
    "/settings/app-keys": "app_keys",
    "/settings/webhooks": "webhooks",
    "/settings/members": "remove_member",
    "/settings/invites": "invite_colleague",
    "/settings/imports": "import_price_list",
    "/settings/payments": "payment_setup",
    "/settings/integrations": "integrations",
    "/settings/storefront": "storefront",
    "/settings/scheduled-reports": "scheduled_report",
    "/integrations/workflows": "workflows",
    "/integrations/incidents": "sync_incidents",
    "/integrations/matching": "integration_matching",
    "/integrations/stock": "integration_stock",
    "/accounting/banking": "bank_statements",
    "/accounting/reports": "profit_loss",
    "/orders": "orders",
    "/invoices": "invoices",
    "/products": "products",
    "/accounting": "accounting",
    "/finance/group-close": "group_close",
    "/finance": "finance",
    "/customers/group": "customer_group",
    "/supply/links": "supply_links",
    "/supply": "supply",
    "/payments": "payment_list",
    "/stock/counts": "stock_count",
    "/stock/negative": "below_zero",
    "/stock": "check_stock",
    "/purchases": "purchase_order",
    "/supplier-bills": "supplier_bill",
    "/supplier-payments": "pay_supplier",
    "/sales-returns": "sales_return",
    "/lots": "lots",
    "/approvals/purchases": "approve_purchase",
    "/till/registers": "till_registers",
    "/till/users": "till_users",
    "/till/vaults": "till_vaults",
    "/till/sales": "till_sales",
    "/till/shifts": "till_shifts",
  },
  field: {
    "/farm/surveys": "field_surveys",
    "/farm": "field_farm",
    "/officer/register": "field_register",
    "/ops/demand": "field_demand",
    "/ops/dispatch": "field_dispatch",
    "/ops/tower": "field_tower",
    "/officer": "field_officer",
    "/ops": "field_ops",
  },
  till: {
    "/sale": "till_sale",
    "/returns": "till_refund",
    "/drawer": "till_drawer",
    "/queue": "till_offline",
  },
}
const uuid = /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/i

export function askFlowHref(
  app: Source,
  origin: string,
  path: string,
  workspace?: string | null
) {
  const apps = appOrigins(app, origin)
  if (!apps) return null
  const topic =
    app === "office" && path === "/"
      ? "office"
      : Object.entries(topics[app]).find(
          ([route]) => path === route || path.startsWith(route + "/")
        )?.[1]
  const params = new URLSearchParams({
    ask: app,
    ...(topic ? { topic } : {}),
    ...(workspace && uuid.test(workspace) ? { workspace } : {}),
  })
  return apps.flow + "/#" + params
}

export function askFlowContext(hash: string) {
  const params = new URLSearchParams(hash.slice(1))
  const app = params.get("ask")
  if (app !== "office" && app !== "field" && app !== "till") return null
  const topic = params.get("topic")
  const workspace = params.get("workspace")
  if (
    (topic &&
      !(app === "office" && topic === "office") &&
      !Object.values(topics[app]).includes(topic)) ||
    (workspace && !uuid.test(workspace))
  )
    return null
  return { app, topic, workspace }
}
