import { sceneKey, type FlowCapability, type SceneKey } from "./capabilities"

/** How often (and when last, ms) the person used each capability on this device. */
export type Uses = Record<string, { n: number; last: number }>

/** Uses before a capability counts as frequent. */
const FREQUENT = 3

/**
 * Deterministic suggestion slots (no AI): 1 frequent · 2 contextual · 3 attention · 4 unfamiliar;
 * free slots take more contextual entries, then the registry order. Same input, same pills.
 */
export function rankPills({
  list,
  scene,
  may,
  uses,
  attention,
  max = 4,
}: {
  list: FlowCapability[]
  scene: SceneKey | undefined
  may: (right: string) => boolean
  uses: Uses
  /** Flow noticed kinds with something open, in Flow noticed order. */
  attention: string[]
  max?: number
}): string[] {
  const here = (c: FlowCapability) =>
    "href" in c.entry && sceneKey(c.entry.href.split("#")[0]!) === scene
  const offered = list.filter(
    (c) => !c.planned && c.rights.every(may) && !here(c)
  )
  const count = (c: FlowCapability) => uses[c.id]?.n ?? 0
  const contextual = offered.filter((c) => scene && c.scenes.includes(scene))
  const frequent = offered
    .filter((c) => count(c) >= FREQUENT)
    .sort(
      (a, b) => count(b) - count(a) || uses[b.id]!.last - uses[a.id]!.last
    )[0]
  const alert = attention
    .map((kind) => offered.find((c) => c.attention === kind))
    .find(Boolean)
  const picked = new Set<FlowCapability>()
  const take = (c?: FlowCapability) => c && picked.add(c)
  take(frequent)
  take(contextual.find((c) => !picked.has(c)))
  if (alert && !picked.has(alert)) take(alert)
  take(offered.find((c) => !picked.has(c) && !count(c)))
  for (const c of [...contextual, ...offered]) take(c)
  return [...picked].slice(0, max).map((c) => c.id)
}

/** "Here's what you can do next" after a completed operation, only what the role may use. */
export const nextActions = (
  list: FlowCapability[],
  operationId: string | undefined,
  may: (right: string) => boolean,
  max = 4
) =>
  operationId
    ? list
        .filter(
          (c) =>
            !c.planned && c.rights.every(may) && c.after?.includes(operationId)
        )
        .slice(0, max)
    : []

// Only these read-only shortcuts may be nominated by the agent. The client owns labels,
// routes and prompts. Period-relative prompts also need a compatible result.
export const FLOW_HINTS = [
  "compare_sales_periods",
  "sales_trend_followup",
  "pending_orders",
  "review_low_stock",
  "open_invoices",
  "find_product",
  "weekly_sales",
  "review_alerts",
]

export function freshCapabilities(list: FlowCapability[], recent: string[]) {
  return list.filter((c) => !c.ops.some((id) => recent.includes(id)))
}

export function followUps(
  list: FlowCapability[],
  operation: string,
  may: (right: string) => boolean,
  pathname: string,
  recent: string[],
  hint?: string
) {
  const available = freshCapabilities(list, [operation, ...recent]).filter(
    (c) => !("href" in c.entry && c.entry.href === pathname)
  )
  const next = nextActions(available, operation, may)
  const suggested = available.find(
    (c) =>
      c.id === hint &&
      FLOW_HINTS.includes(c.id) &&
      !c.write &&
      !c.planned &&
      c.rights.every(may) &&
      (!["compare_sales_periods", "sales_trend_followup"].includes(c.id) ||
        next.includes(c))
  )
  return [...new Set(suggested ? [suggested, ...next] : next)].map((c) => c.id)
}
