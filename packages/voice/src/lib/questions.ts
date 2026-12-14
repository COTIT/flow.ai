import type { VoiceOutcome } from "./client-contract"
import type { ResultView } from "./views"

type Resource =
  Extract<ResultView, { kind: "records" }>["resource"] | "warehouses"
export type Candidate = {
  id: string
  label: string
  detail: string | null
  defaultWarehouse?: boolean
  evidence?: "match" | "default"
  matched?: string
}
export type Candidates = Partial<Record<Resource, Candidate[]>>
const choices = ["stock_change", "date_range", "output", "setup"] as const
type Choice = (typeof choices)[number]
function knownChoice(value: unknown): value is Choice {
  return choices.some((choice) => value === choice)
}

export type Question = {
  question: string
  resource?: Resource
  choices?: Choice
  rows: Candidate[]
}
export type Questions = { requestId: string; items: Question[] }

const lists = new Map<string, Resource>([
  ["products_list", "products"],
  ["orders_list", "orders"],
  ["invoices_list", "invoices"],
  ["lots_list", "lots"],
  ["warehouses_list", "warehouses"],
])
const object = (v: unknown): v is Record<string, unknown> =>
  !!v && typeof v === "object" && !Array.isArray(v)
const text = (v: unknown) =>
  typeof v === "string" && v.trim() ? v.trim() : null

/** Only the most recent completed list in this request can supply labels. A failed refresh clears it. */
export function rememberCandidates(
  candidates: Candidates,
  operation: string,
  result: VoiceOutcome
) {
  const resource = lists.get(operation)
  if (!resource) return
  delete candidates[resource]
  if (result.status !== "completed") return
  if (resource === "warehouses") {
    const rows = object(result.data) ? result.data.data : null
    if (!Array.isArray(rows)) return
    candidates.warehouses = rows.flatMap((row): Candidate[] => {
      if (!object(row)) return []
      const id = text(row.id)
      const label = text(row.name)
      return id && label
        ? [
            {
              id,
              label,
              detail: text(row.formatted_location),
              defaultWarehouse: row.default_warehouse === true,
            },
          ]
        : []
    })
  } else if (
    result.view?.kind === "records" &&
    result.view.resource === resource
  ) {
    candidates[resource] = result.view.rows
  }
}

const words = (s: string) => s.toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? []

/** IDs can rank verified rows. Only a unique match to the user's words or a verified default earns a badge. */
function rank(rows: Candidate[], ids: string[], request: string): Candidate[] {
  const terms = new Set(words(request))
  const matches = rows.map((row) => {
    const matched = new Set(
      words([row.label, row.detail].join(" ")).filter((term) => terms.has(term))
    )
    return {
      row,
      matched,
      score: matched.size,
      order: ids.includes(row.id) ? ids.indexOf(row.id) : ids.length,
    }
  })
  matches.sort((a, b) => b.score - a.score || a.order - b.order)
  const best = matches[0]
  const defaults = matches.filter(({ row }) => row.defaultWarehouse)
  const unique = best && best.score > (matches[1]?.score ?? 0)
  const recommended = unique
    ? best
    : !best?.score && defaults.length === 1
      ? defaults[0]
      : null
  if (recommended) {
    matches.splice(matches.indexOf(recommended), 1)
    matches.unshift(recommended)
  }
  return matches.slice(0, 5).map((item) => {
    if (item !== recommended) return item.row
    return unique
      ? {
          ...item.row,
          evidence: "match",
          matched: [...item.matched].join(" · "),
        }
      : { ...item.row, evidence: "default" }
  })
}

/** The agent supplies questions and optional record ordering, never labels, actions or approval. */
export function parseQuestions(
  raw: unknown,
  candidates: Candidates,
  request: string
): Question[] | null {
  if (typeof raw !== "string" || raw.length > 6000) return null
  let parsed: unknown
  try {
    parsed = JSON.parse(raw)
  } catch {
    return null
  }
  if (!Array.isArray(parsed) || !parsed.length || parsed.length > 5) return null
  const items: Question[] = []
  for (const entry of parsed) {
    if (
      !object(entry) ||
      Object.keys(entry).some(
        (key) => !["question", "resource", "choices", "ids"].includes(key)
      )
    )
      return null
    const question = text(entry.question)
    if (!question || question.length > 240) return null
    // A clarification always offers free text. Keep credential entry on the
    // secure Office page, even if the agent deviates from its instructions.
    if (
      /\b(?:api[ _-]?(?:keys?|sleutels?)|ufunguo wa api|funguo za api|secret|password|wachtwoord|nenosiri|pin|access token)\b/iu.test(
        question.normalize("NFKC")
      )
    ) return null
    const { resource, choices, ids = [] } = entry
    if (resource !== undefined) {
      if (
        typeof resource !== "string" ||
        lists.get(`${resource}_list`) !== resource ||
        choices !== undefined
      )
        return null
      if (!Array.isArray(ids) || ids.length > 5 || ids.some((id) => !text(id)))
        return null
      const key = resource as Resource
      items.push({
        question,
        resource: key,
        rows: rank(candidates[key] ?? [], ids, request),
      })
    } else {
      if ("ids" in entry || (choices !== undefined && !knownChoice(choices)))
        return null
      items.push({ question, choices, rows: [] })
    }
  }
  return items
}
