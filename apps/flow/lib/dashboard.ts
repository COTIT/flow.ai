import type {
  FlowMetric,
  FlowPeriod,
  FlowComponentType,
} from "@verzo/api-client/model"
export const metrics: FlowMetric[] = [
  "sales.gross",
  "orders.pending",
  "stock.below_minimum",
  "invoices.overdue",
  "sales.net",
  "orders.draft",
  "invoices.unpaid",
]
export const periods: FlowPeriod[] = [
  "last_7_days",
  "this_week",
  "last_week",
  "this_month",
  "today",
  "yesterday",
]
export const types: FlowComponentType[] = [
  "line_chart",
  "bar_chart",
  "metric_card",
]
export type Tile = {
  metric: FlowMetric
  type: FlowComponentType
  period: FlowPeriod
  wide: boolean
}
export function tile(metric: FlowMetric): Tile {
  return {
    metric,
    type: metric.startsWith("sales.") ? "line_chart" : "metric_card",
    period: "last_7_days",
    wide: false,
  }
}
export function readTiles(value: string | null, allowed: FlowMetric[]): Tile[] {
  const fallback = allowed.slice(0, 4).map(tile)
  if (!value) return fallback
  try {
    const list: Tile[] = JSON.parse(value)
    if (
      !Array.isArray(list) ||
      list.length > metrics.length ||
      new Set(list.map((x) => x.metric)).size !== list.length
    )
      return fallback
    const filtered = list.filter(
      (x) =>
        allowed.includes(x.metric) &&
        periods.includes(x.period) &&
        types.includes(x.type) &&
        typeof x.wide === "boolean" &&
        (x.metric.startsWith("sales.") || x.type === "metric_card")
    )
    return filtered.length ? filtered : fallback
  } catch {
    return fallback
  }
}
// Only alter a local preview. Unknown instructions leave the whole layout untouched.
const phrases: [FlowMetric, RegExp][] = [
  ["sales.net", /net sales|sales without vat|omzet zonder|mauzo bila/],
  ["sales.gross", /sales|omzet|verkoop|mauzo/],
  ["stock.below_minimum", /stock|voorraad|stoo|hisa/],
  ["orders.draft", /draft orders|conceptorder|rasimu/],
  ["orders.pending", /orders|bestelling|\boda\b/],
  ["invoices.unpaid", /unpaid|onbetaald|hayajalipwa/],
  ["invoices.overdue", /invoice|factu|ankara/],
]
export function propose(
  layout: Tile[],
  allowed: FlowMetric[],
  request: string
): Tile[] | null {
  const next = [...layout]
  for (const clause of request
    .toLowerCase()
    .split(/[,;]|\b(?:and|en|na)\b/)
    .map((v) => v.trim())
    .filter(Boolean)) {
    const metric = phrases.find(([, pattern]) => pattern.test(clause))?.[0]
    if (!metric || !allowed.includes(metric)) return null
    const at = next.findIndex((x) => x.metric === metric)
    const item = at === -1 ? tile(metric) : { ...next.splice(at, 1)[0]! }
    if (/remove|hide|verwijder|verberg|ondoa|ficha/.test(clause)) {
      if (at === -1) return null
      continue
    }
    const type = /bars?|staaf|nguzo/.test(clause)
      ? "bar_chart"
      : /\bline\b|lijn|mstari/.test(clause)
        ? "line_chart"
        : /number|metric|getal|namba/.test(clause)
          ? "metric_card"
          : null
    if (
      /last month|previous month|vorige maand|mwezi uliopita|\b(?!7\b)\d+ (days|dagen)|siku (?!7\b)\d+/.test(
        clause
      )
    )
      return null
    const period = /today|vandaag|leo\b/.test(clause)
      ? "today"
      : /yesterday|gisteren|jana/.test(clause)
        ? "yesterday"
        : /month|maand|mwezi/.test(clause)
          ? "this_month"
          : /last week|vorige week|wiki iliyopita/.test(clause)
            ? "last_week"
            : /week|wiki/.test(clause)
              ? "this_week"
              : /7 days|7 dagen|siku 7/.test(clause)
                ? "last_7_days"
                : null
    if (
      !metric.startsWith("sales.") &&
      (period || (type && type !== "metric_card"))
    )
      return null
    if (type) item.type = type
    if (period) item.period = period
    if (/wide|breed|pana/.test(clause)) item.wide = true
    next.splice(
      /first|top|eerste|bovenaan|kwanza/.test(clause)
        ? 0
        : at === -1
          ? next.length
          : at,
      0,
      item
    )
  }
  return next.length && JSON.stringify(next) !== JSON.stringify(layout)
    ? next
    : null
}
