import "server-only"
import { voiceHelp, voiceMessages } from "@verzo/i18n/voice"
import {
  discoverTools,
  getOperation,
  isToolAllowed,
  matchesTerm,
  queryTerms,
  type Tool,
} from "./catalog"
import { rightFor } from "../routes"
import { PAGES } from "./pages"
import { HELP_TOPICS } from "@verzo/voice/lib/help"
import { CAPABILITIES, rotated, type Available } from "@verzo/voice/lib/capabilities"

const messages = voiceMessages
export const voiceText = (language?: string | null) =>
  messages[(language ?? "en") as keyof typeof messages]?.voice ?? messages.en.voice

const runnable = (id: string) => {
  const op = getOperation(id)
  return op?.disposition === "execute" && op.availability !== "unavailable"
    ? op
    : undefined
}

/** Curated entries whose operations the voice catalog can run, with their rights (for chips). */
export function availableCapabilities(): Available[] {
  return CAPABILITIES.flatMap(({ ops, ...entry }) => {
    const tools = ops.map(runnable)
    if (tools.some((tool) => !tool || tool.authorization.roleAnyOf.length))
      return []
    const rights = (key: "allOf" | "anyOf") => [
      ...new Set(tools.flatMap((tool) => tool!.authorization[key])),
    ]
    return [
      { ...entry, rights: { allOf: rights("allOf"), anyOf: rights("anyOf") } },
    ]
  })
}

/** The "What can you do?" answer: at most seven plain items the member may use, grouped. */
export function describeCapabilities(
  permissions: string[],
  language?: string | null
) {
  const text = voiceText(language)
  const labels = text.capabilities as Record<string, { label: string }>
  const groups = text.capabilityGroups as Record<string, string>
  const allowed = new Set(
    CAPABILITIES.filter((c) =>
      c.ops.every((id) => {
        const tool = runnable(id)
        return tool && isToolAllowed(tool, permissions)
      })
    ).map((c) => c.id)
  )
  const items = rotated(availableCapabilities(), 0)
    .filter((c) => allowed.has(c.id))
    .slice(0, 7)
  return {
    groups: [...new Set(items.map((c) => c.module))].map((module) => ({
      group: groups[module],
      items: items
        .filter((c) => c.module === module)
        .map((c) => labels[c.id]!.label),
    })),
    pages: text.pagesHint,
  }
}

type HelpText = {
  questions: string[]
  answer: string
  office: string
  flow?: string
}
const helpText = (language?: string | null) =>
  voiceHelp[(language ?? "en") as keyof typeof voiceHelp] ?? voiceHelp.en
// Every language's questions count: people mix English words into Dutch and Swahili.
const helpWords = new Map(
  HELP_TOPICS.map((topic) => [
    topic.id,
    Object.values(voiceHelp)
      .flatMap(
        (h) => (h.topics as Record<string, HelpText>)[topic.id]!.questions
      )
      .join(" ")
      .toLowerCase(),
  ])
)

/** The help topic a question is about: most matching words wins, earlier topic on a tie. */
function helpTopic(question: string) {
  const terms = queryTerms(question).map((t) =>
    t.length > 4 ? t.replace(/s$/, "") : t
  )
  let best: { topic: (typeof HELP_TOPICS)[number]; score: number } | undefined
  for (const topic of HELP_TOPICS) {
    const words = helpWords.get(topic.id)!
    const score = terms.filter((term) => matchesTerm(words, term)).length
    if (score > (best?.score ?? 0)) best = { topic, score }
  }
  // One matching word is enough only for a one- or two-word question.
  return best && (best.score >= 2 || terms.length <= 2) ? best.topic : undefined
}

const grants = (right: string, permissions: string[]) =>
  isToolAllowed(
    {
      authorization: { allOf: [right], anyOf: [], roleAnyOf: [] },
    } as unknown as Tool,
    permissions
  )

/** The "how do I…?" answer, filtered by the member's rights; a read topic carries its live tool. */
export function describeHelp(
  question: string,
  permissions: string[],
  language?: string | null
) {
  const help = helpText(language)
  const topic = helpTopic(question)
  if (!topic)
    return {
      topic: null,
      allowed: true,
      answer: help.noTopic,
      tools: [] as Tool[],
    }
  const tools = topic.ops.map((id) => getOperation(id)!)
  const right = topic.right ?? (topic.route && rightFor(topic.route))
  const allowed = tools.length
    ? tools.every((tool) => isToolAllowed(tool, permissions))
    : !right || grants(right, permissions)
  if (!allowed)
    return {
      topic: topic.id,
      allowed,
      answer: help.restricted,
      tools: [] as Tool[],
    }
  const text = (help.topics as Record<string, HelpText>)[topic.id]!
  const read = tools.find((tool) => tool.risk === "read")
  const page = PAGES.find((p) => p.route === topic.route && !p.record)?.id
  return {
    topic: topic.id,
    allowed,
    answer: text.answer,
    office: text.office,
    ...(text.flow ? { flow: text.flow } : {}),
    ...(page ? { page } : {}),
    tools: read ? discoverTools(read.id, permissions) : [],
  }
}
