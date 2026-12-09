/** Office detail pages a voice write can point at; the param is always the record's uuid. */
const PAGES = new Set(["orders", "invoices", "products", "lots"])
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i

export type RecordLink = { label: string | null; href: string }

const record = (data: unknown): Record<string, unknown> | undefined => {
  if (!data || typeof data !== "object" || Array.isArray(data)) return
  const value = data as Record<string, unknown>
  return typeof value.id === "string" ? value : record(value.data)
}

/** The record a completed write created or changed, as an office link. The label is the
 * record's own number or name; null when the response does not carry one. */
export function recordLinks(
  action: { write: boolean; path: string },
  data: unknown
): RecordLink[] {
  const run =
    reportRun(action.path, data) ?? integrationScreen(action.path, data)
  if (run) return [run]
  if (!action.write) return []
  const [, , , resource, pathId] = action.path.split(/[/?]/)
  if (!resource || !PAGES.has(resource)) return []
  const body = record(data)
  const id = pathId && UUID.test(pathId) ? pathId : body?.id
  if (typeof id !== "string" || !UUID.test(id)) return []
  const own = body?.id === id ? body : undefined
  // A carrier label (EasyPost): its order prints it; carrier and tracking code name it.
  const parcel = /^shipments\/[^/]+\/label(\/void)?$/.test(action.path.split(/[/?]/).slice(5).join("/"))
    ? (body?.label as Record<string, unknown> | undefined)
    : undefined
  if (parcel) {
    const name = [parcel.carrier, parcel.tracking_code].filter((v) => typeof v === "string" && v.trim()).join(" ")
    return [{ label: name || null, href: `/${resource}/${id.toLowerCase()}` }]
  }
  const label = [own?.number, own?.name, own?.title, own?.reference].find(
    (item): item is string => typeof item === "string" && item.trim() !== ""
  )
  return [{ label: label ?? null, href: `/${resource}/${id.toLowerCase()}` }]
}

/** A WF-05 report run (started or read by Verzo) as its Office page. */
function reportRun(path: string, data: unknown): RecordLink | undefined {
  const [, , , a, b, c, pathId] = path.split(/[/?]/)
  if (a !== "reports" || b !== "cross" || c !== "runs") return
  const body = (data as { data?: { report_run_id?: unknown; id?: unknown } })
    ?.data
  const id = pathId ?? body?.report_run_id
  if (typeof id !== "string" || !UUID.test(id)) return
  return { label: null, href: `/reports/cross/runs/${id.toLowerCase()}` }
}

const CASE_SCREENS: Record<string, string> = {
  wf02_match: "/integrations/matching",
  wf04_stock: "/integrations/stock",
}

/** One integration check, case or sync problem as its Office screen (lists show their own rows). */
function integrationScreen(
  path: string,
  data: unknown
): RecordLink | undefined {
  const [, , , a, b, c] = path.split(/[/?]/)
  const body = (
    data as { data?: { workflow_key?: unknown; stock_check_id?: unknown } }
  )?.data
  let href: string | undefined
  if (a === "review-cases" && b) href = CASE_SCREENS[String(body?.workflow_key)]
  else if (a === "workflows" && b === "incidents" && c)
    href = "/integrations/incidents"
  else if (a === "workflows" && b === "matches" && c)
    href = "/integrations/matching"
  else if (
    a === "workflows" &&
    b === "stock-checks" &&
    (c || body?.stock_check_id)
  )
    href = "/integrations/stock"
  return href ? { label: null, href } : undefined
}
