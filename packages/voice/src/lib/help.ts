/**
 * How-to help the voice assistant answers through discovery (`help: <question>`).
 * Text lives in `@verzo/i18n` `voice/help/<lang>.json` under `topics.<id>`.
 * `ops`: voice operations that do the task; the member needs the rights of all of them.
 * `route`: the Office screen; when `ops` is empty its right (Office `rightFor`) decides access.
 * `right`: the right that decides access when neither ops nor the screen carry one.
 * help.test.ts proves every op is executable and every text exists, so nothing here is invented.
 */
export type HelpTopic = {
  id: string
  ops: string[]
  route?: string
  right?: string
}

export const HELP_TOPICS: HelpTopic[] = [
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
  { id: "weekly_sales", ops: ["orders_sales_summary"] },
  { id: "till_sales", ops: ["till_sales_list"], route: "/till/sales" },
  { id: "till_shifts", ops: ["till_shifts_list"], route: "/till/shifts" },
  // Products and stock
  { id: "add_product", ops: ["products_create"], route: "/products" },
  { id: "change_price", ops: ["products_update"], route: "/products" },
  { id: "import_price_list", ops: ["products_update"] },
  { id: "check_stock", ops: ["stock_list"], route: "/stock" },
  { id: "adjust_stock", ops: ["stock_set_levels"], route: "/stock" },
  { id: "below_zero", ops: ["stock_negative"], route: "/stock/negative" },
  { id: "stock_count", ops: [], route: "/stock/counts" },
  { id: "batch_passport", ops: ["lots_passport_publish"], route: "/lots" },
  // Buying
  { id: "purchase_order", ops: [], route: "/purchases" },
  // Deciding needs integration.approve (approve_high above the threshold); owners and admins too.
  { id: "approve_purchase", ops: [], right: "integration.approve" },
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
  // Flow
  { id: "arrange_flow", ops: ["flow_scenes_update"] },
  { id: "morning_briefing", ops: ["attention_priorities"] },
  { id: "history", ops: [] },
]
