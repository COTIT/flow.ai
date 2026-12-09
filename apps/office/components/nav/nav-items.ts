import {
  Archive,
  ArrowLeftRight,
  Banknote,
  BookCheck,
  BookOpen,
  Boxes,
  Building2,
  Calculator,
  CalendarClock,
  ClipboardCheck,
  CreditCard,
  FileText,
  FileUp,
  Globe,
  KeyRound,
  Layers,
  LayoutGrid,
  ListChecks,
  Package,
  PackagePlus,
  Percent,
  Plug,
  Receipt,
  RefreshCw,
  Scale,
  Settings,
  ShoppingBag,
  ShoppingBasket,
  ShoppingCart,
  Store,
  Tags,
  Truck,
  Undo2,
  UserPlus,
  Users,
  Warehouse,
  Workflow,
  Zap,
  type LucideIcon,
} from "lucide-react"

/** One page in the menu (same shape as shell.tsx's Item, without the old flat `group`). */
export type Item = {
  href: string
  /** Every path under this prefix marks the item current. */
  match: string
  /** i18n key, e.g. "nav.orders". */
  label: string
  icon: LucideIcon
  /** A gold pill with a list's total: open orders, supply links waiting for us. */
  count?: "orders" | "supply"
}

export type NavColumn = { heading?: string; items: Item[] }

/** A button that opens a flyout of pages, laid out in columns. */
export type NavGroup = {
  id: string
  label: string
  icon: LucideIcon
  columns: NavColumn[]
}

export type NavNode =
  { kind: "link"; item: Item } | ({ kind: "group" } & NavGroup)

export type NavTree = {
  /** Side-by-side tiles under Recent. */
  start: Item[]
  main: NavNode[]
  /** Pinned to the foot, above the user tile. */
  end: NavNode[]
}

const i = (
  href: string,
  label: string,
  icon: LucideIcon,
  extra: Partial<Item> = {}
): Item => ({ href, match: href, label, icon, ...extra })

const group = (
  id: string,
  label: string,
  icon: LucideIcon,
  columns: NavColumn[]
): NavNode => ({ kind: "group", id, label, icon, columns })

export const navTree: NavTree = {
  start: [i("/", "nav.overview", LayoutGrid)],
  main: [
    group("sell", "navx.sell", Store, [
      {
        items: [
          i("/orders", "nav.orders", ShoppingBag, { count: "orders" }),
          i("/invoices", "nav.invoices", FileText),
          i("/payments", "nav.payments", CreditCard),
          i("/sales-returns", "nav.salesReturns", Undo2),
          i("/till/registers", "nav.till", Calculator, { match: "/till" }),
        ],
      },
    ]),
    group("stock", "navx.productsStock", Warehouse, [
      {
        items: [
          i("/products", "nav.products", Package),
          i("/products/categories", "nav.categories", Tags),
          i("/stock", "nav.stock", Archive),
          i("/lots", "nav.lots", Layers),
          i("/supply/links", "nav.supply", Truck, {
            match: "/supply",
            count: "supply",
          }),
        ],
      },
    ]),
    group("buy", "navx.buy", ShoppingCart, [
      {
        items: [
          i("/purchases", "nav.purchases", ShoppingBasket),
          i("/supplier-bills", "nav.supplierBills", Receipt),
          i("/supplier-payments", "nav.supplierPayments", Banknote),
          i("/purchase-returns", "nav.purchaseReturns", Undo2),
          i("/approvals/purchases", "nav.purchaseApprovals", ClipboardCheck, {
            match: "/approvals",
          }),
          i("/integrations/matching", "nav.matching", ListChecks),
        ],
      },
    ]),
    group("group", "navx.group", Building2, [
      {
        heading: "navx.partners",
        items: [
          i("/customers/group", "nav.groupCustomers", Users),
          i("/integrations/vendors", "nav.groupVendors", Users),
          i("/integrations/credit", "nav.groupCredit", CreditCard),
          i("/integrations/bank-changes", "nav.bankChanges", Banknote),
          i("/integrations/items", "nav.groupItems", PackagePlus),
        ],
      },
      {
        heading: "navx.intercompany",
        items: [
          i("/integrations/intercompany", "nav.intercompany", ArrowLeftRight),
          i("/integrations/ic-orders", "nav.icOrders", ArrowLeftRight),
          i("/integrations/ic-bills", "nav.icBills", Receipt),
          i("/integrations/in-transit", "nav.groupInTransit", Truck),
          i("/integrations/returns", "nav.groupReturns", Undo2),
          i("/integrations/dispatch", "nav.dispatch", Truck),
        ],
      },
      {
        heading: "navx.stockAcross",
        items: [
          i("/integrations/stock", "nav.stockChecks", Boxes),
          i("/integrations/replenishment", "nav.replenishment", PackagePlus),
        ],
      },
      {
        heading: "navx.closeControl",
        items: [
          i("/finance/group-close", "nav.groupClose", BookCheck),
          i("/finance/group-receivables", "nav.groupReceivables", Receipt),
          i("/integrations/fx-rates", "nav.groupFxRates", ArrowLeftRight),
          i("/integrations/access", "nav.groupAccess", KeyRound),
          i("/integrations/incidents", "nav.syncProblems", RefreshCw),
          i("/integrations/workflows", "nav.workflows", Workflow),
          i("/reports/cross", "nav.crossReports", Scale),
        ],
      },
    ]),
    {
      kind: "link",
      item: i("/accounting/journals", "nav.accounting", BookOpen, {
        match: "/accounting",
      }),
    },
  ],
  end: [
    group("settings", "navx.settings", Settings, [
      {
        heading: "navx.business",
        items: [
          i("/settings/taxes", "nav.taxes", Percent),
          i("/settings/payments", "nav.paymentSettings", CreditCard),
          i("/settings/shipping", "nav.shippingSettings", Truck),
          i("/settings/storefront", "nav.storefront", Globe),
          i("/settings/imports", "nav.imports", FileUp),
          i(
            "/settings/scheduled-reports",
            "nav.scheduledReports",
            CalendarClock
          ),
        ],
      },
      {
        heading: "navx.teamConnections",
        items: [
          i("/settings/members", "nav.members", Users),
          i("/settings/invites", "nav.invites", UserPlus),
          i("/settings/integrations", "nav.integrations", Plug),
          i("/settings/app-keys", "nav.appKeys", KeyRound),
          i("/settings/webhooks", "nav.webhooks", Zap),
        ],
      },
    ]),
  ],
}

/** One page with where it sits, for search and pins: "Exchange rates · Group · Close & control". */
export type FlatItem = Item & { section?: string; column?: string }

export function flatten(tree: NavTree): FlatItem[] {
  const out: FlatItem[] = [...tree.start]
  for (const node of [...tree.main, ...tree.end]) {
    if (node.kind === "link") out.push(node.item)
    else
      for (const col of node.columns)
        for (const item of col.items)
          out.push({ ...item, section: node.label, column: col.heading })
  }
  return out
}

/** The page the path belongs to: the longest matching prefix (/products/categories is Categories). */
export function currentItem(tree: NavTree, pathname: string) {
  return flatten(tree)
    .filter(
      (x) =>
        pathname === x.match ||
        (x.match !== "/" && pathname.startsWith(`${x.match}/`))
    )
    .sort((a, b) => b.match.length - a.match.length)[0]
}

/** The tree without pages the member may not open; groups and columns left empty disappear. */
export function visibleTree(
  tree: NavTree,
  canSee: (href: string) => boolean
): NavTree {
  const nodes = (list: NavNode[]) =>
    list.flatMap((node): NavNode[] => {
      if (node.kind === "link") return canSee(node.item.href) ? [node] : []
      const columns = node.columns
        .map((c) => ({ ...c, items: c.items.filter((x) => canSee(x.href)) }))
        .filter((c) => c.items.length)
      return columns.length ? [{ ...node, columns }] : []
    })
  return {
    start: tree.start.filter((x) => canSee(x.href)),
    main: nodes(tree.main),
    end: nodes(tree.end),
  }
}

export const MAX_PINS = 3
/** Pinned and Recent share four rows so the menu fits a 768px-tall screen without scrolling. */
export const MAX_QUICK = 4
export const MAX_RECENT = 3

/** Recent pages to show: newest first, never a pinned or the current page, within the shared rows. */
export function recentToShow(
  recents: string[],
  pins: string[],
  current: string | undefined
) {
  const room = Math.min(MAX_RECENT, MAX_QUICK - pins.length)
  // The page being opened leads at once, before the API's answer, so rows never move a second later.
  return [...new Set(current ? [current, ...recents] : recents)]
    .filter((h) => !pins.includes(h))
    .slice(0, Math.max(0, room))
}

/** Lower case, accents dropped: "Échange" finds "echange". */
export const fold = (s: string) =>
  s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase()

/** Pages whose label, section or column contains every word typed. Label matches come first. */
export function searchPages<
  T extends { label: string; section?: string; column?: string },
>(items: T[], query: string, t: (key: string) => string): T[] {
  const words = fold(query).split(/\s+/).filter(Boolean)
  if (!words.length) return []
  const scored = items.flatMap((x) => {
    const label = fold(t(x.label))
    const where = fold(
      [x.section, x.column]
        .filter(Boolean)
        .map((k) => t(k!))
        .join(" ")
    )
    if (!words.every((w) => label.includes(w) || where.includes(w))) return []
    const score = words.filter((w) => label.includes(w)).length
    return [{ x, score }]
  })
  return scored.sort((a, b) => b.score - a.score).map((s) => s.x)
}
