/** The server authorizes topics before returning their static destination IDs. */
type HelpDestination = {
  app: "office" | "flow" | "field" | "till" | "shop" | "landing"
  path: string
}

export type HelpTopic = {
  id: string
  ops: string[]
  route?: string
  app?: HelpDestination["app"]
  roles?: string[]
  right?: string
}

export const HELP_TOPICS: HelpTopic[] = [
  { id: "office", route: "/", ops: [] },
  { id: "accounting", route: "/accounting", ops: [] },
  {
    id: "finance",
    route: "/finance/group-receivables",
    right: "integration.view",
    ops: [],
  },
  { id: "products", route: "/products", ops: ["products_list"] },
  { id: "orders", route: "/orders", ops: ["orders_list"] },
  { id: "invoices", route: "/invoices", ops: ["invoices_list"] },
  { id: "lots", route: "/lots", ops: ["lots_list"] },
  { id: "supply", route: "/supply/transfers", ops: ["supply_chain_list"] },
  {
    id: "till_registers",
    route: "/till/registers",
    ops: ["till_registers_list"],
  },
  { id: "till_users", route: "/till/users", ops: ["till_users_list"] },
  { id: "till_vaults", route: "/till/vaults", ops: ["till_vaults_list"] },
  {
    id: "field_officer",
    app: "field",
    route: "/officer",
    roles: ["field_officer", "ops", "admin"],
    ops: [],
  },
  {
    id: "field_ops",
    app: "field",
    route: "/ops",
    roles: ["ops", "admin"],
    ops: [],
  },
  // Sales
  { id: "create_order", ops: ["orders_create"], route: "/orders" },
  { id: "invoice_order", ops: ["orders_invoice"], route: "/orders" },
  { id: "email_invoice", ops: ["invoices_send"], route: "/invoices" },
  { id: "resend_invoice", ops: ["invoices_resend"], route: "/invoices" },
  {
    id: "record_payment",
    ops: ["invoice_payments_create"],
    route: "/invoices",
  },
  { id: "open_invoices", ops: ["invoices_list"], route: "/invoices" },
  { id: "sales_return", ops: [], route: "/sales-returns" },
  { id: "weekly_sales", route: "/orders", ops: ["orders_sales_summary"] },
  { id: "till_sales", ops: ["till_sales_list"], route: "/till/sales" },
  { id: "till_shifts", ops: ["till_shifts_list"], route: "/till/shifts" },
  // Products and stock
  { id: "add_product", ops: ["products_create"], route: "/products" },
  { id: "change_price", ops: ["products_update"], route: "/products" },
  {
    id: "import_price_list",
    route: "/settings/imports",
    ops: ["products_update"],
  },
  { id: "check_stock", ops: ["stock_list"], route: "/stock" },
  { id: "adjust_stock", ops: ["stock_set_levels"], route: "/stock" },
  { id: "below_zero", ops: ["stock_negative"], route: "/stock/negative" },
  { id: "stock_count", ops: [], route: "/stock/counts" },
  { id: "batch_passport", ops: ["lots_passport_publish"], route: "/lots" },
  // Buying
  { id: "purchase_order", ops: [], route: "/purchases" },
  // Deciding needs integration.approve (approve_high above the threshold); owners and admins too.
  {
    id: "approve_purchase",
    route: "/approvals/purchases",
    ops: [],
    right: "integration.approve",
  },
  { id: "supplier_bill", ops: [], route: "/supplier-bills" },
  { id: "pay_supplier", ops: [], route: "/supplier-payments" },
  // Accounting
  {
    id: "profit_loss",
    ops: ["accounting_profit_and_loss"],
    route: "/accounting/reports",
  },
  {
    id: "bank_statements",
    ops: ["bank_statements_list"],
    route: "/accounting/banking",
  },
  // Team and settings
  { id: "invite_colleague", ops: ["invites_send"], route: "/settings/invites" },
  { id: "remove_member", ops: ["users_remove"], route: "/settings/members" },
  {
    id: "scheduled_report",
    ops: ["scheduled_reports_create"],
    route: "/settings/scheduled-reports",
  },
  {
    id: "storefront",
    ops: ["storefront_design_edit"],
    route: "/settings/storefront",
  },
  { id: "integrations", ops: [], route: "/settings/integrations" },
  {
    id: "integration_setup",
    ops: [],
    route: "/settings/integrations",
    right: "integration.manage",
  },
  // Flow
  { id: "arrange_flow", route: "/", app: "flow", ops: ["flow_scenes_update"] },
  {
    id: "morning_briefing",
    route: "/",
    app: "flow",
    ops: ["attention_priorities"],
  },
  { id: "history", route: "/history", app: "flow", ops: [] },
  { id: "flow_explore", app: "flow", route: "/explore", ops: [] },
  // Secure settings stay in Office. No credential tool is ever offered.
  { id: "easypost", route: "/settings/shipping#shipping-easypost", ops: [] },
  { id: "shipping", route: "/settings/shipping", ops: [] },
  { id: "app_keys", route: "/settings/app-keys", ops: [] },
  { id: "webhooks", route: "/settings/webhooks", ops: [] },
  { id: "payment_setup", route: "/settings/payments", ops: [] },
  {
    id: "workflows",
    route: "/integrations/workflows",
    ops: ["workflows_runs_list"],
  },
  {
    id: "sync_incidents",
    route: "/integrations/incidents",
    ops: ["workflows_incidents_list"],
  },
  {
    id: "integration_matching",
    route: "/integrations/matching",
    ops: ["workflows_matches_list"],
  },
  {
    id: "integration_stock",
    route: "/integrations/stock",
    ops: ["workflows_stock_checks_list"],
  },
  {
    id: "customer_group",
    route: "/customers/group",
    ops: ["group_parties_search"],
  },
  {
    id: "group_close",
    route: "/finance/group-close",
    right: "integration.view",
    ops: [],
  },
  {
    id: "cross_reports",
    route: "/reports/cross",
    right: "integration.view",
    ops: [],
  },
  { id: "supply_links", route: "/supply/links", ops: ["supply_links_list"] },
  { id: "purchase_return", route: "/purchase-returns", ops: [] },
  { id: "payment_list", route: "/payments", ops: [] },
  { id: "warehouses", route: "/stock/warehouses", ops: ["warehouses_list"] },
  { id: "taxes", route: "/settings/taxes", ops: ["tax_profiles_list"] },
  {
    id: "journals",
    route: "/accounting/journals",
    ops: ["accounting_journals_list"],
  },
  { id: "search", route: "/search", ops: ["search_quick"] },
  // Field surfaces have their own membership, even for workspace owners.
  {
    id: "field_farm",
    app: "field",
    route: "/farm/my-farm",
    roles: ["farmer"],
    ops: ["farm_records_farms_list"],
  },
  {
    id: "field_surveys",
    app: "field",
    route: "/farm/surveys",
    roles: ["farmer"],
    ops: ["farm_surveys_list"],
  },
  {
    id: "field_register",
    app: "field",
    route: "/officer/register",
    roles: ["field_officer", "ops", "admin"],
    ops: [],
  },
  {
    id: "field_demand",
    app: "field",
    route: "/ops/demand",
    roles: ["ops", "admin"],
    ops: ["farm_market_demands_list"],
  },
  {
    id: "field_delivery",
    app: "field",
    route: "/ops/dispatch",
    roles: ["ops", "admin"],
    ops: ["farm_supply_options"],
  },
  {
    id: "field_dispatch",
    app: "field",
    route: "/ops/dispatch",
    roles: ["ops", "admin"],
    ops: ["farm_supply_dispatch_options"],
  },
  {
    id: "field_tower",
    app: "field",
    route: "/ops/tower/production",
    roles: ["ops", "admin"],
    ops: ["farm_tower_production"],
  },
  // Till has a separate device session. Office access never substitutes for its sign-in.
  {
    id: "till_pair",
    route: "/till/registers",
    right: "cashregister.update",
    ops: [],
  },
  {
    id: "till_sale",
    app: "till",
    route: "/sale",
    right: "cashregister.list",
    ops: [],
  },
  {
    id: "till_drawer",
    app: "till",
    route: "/drawer",
    right: "cashregister.list",
    ops: [],
  },
  {
    id: "till_refund",
    app: "till",
    route: "/returns",
    right: "cashregister.list",
    ops: [],
  },
  {
    id: "till_offline",
    app: "till",
    route: "/queue",
    right: "cashregister.list",
    ops: [],
  },
  { id: "shop_checkout", app: "shop", route: "/shop", ops: [] },
  { id: "shop_passport", app: "shop", route: "/b", ops: [] },
  { id: "landing", app: "landing", route: "/#journey", ops: [] },
  { id: "support", ops: [] },
]

export const HELP_DESTINATIONS: Record<string, HelpDestination> =
  Object.fromEntries(
    HELP_TOPICS.flatMap(({ id, app = "office", route }) =>
      route ? [[id, { app, path: route }]] : []
    )
  )
