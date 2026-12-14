import "server-only"
import { voiceHelp, voiceMessages } from "@sayla/i18n/voice"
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
import { HELP_TOPICS } from "@sayla/voice/lib/help"
import {
  CAPABILITIES,
  rotated,
  type Available,
} from "@sayla/voice/lib/capabilities"

const messages = voiceMessages
export const voiceText = (language?: string | null) =>
  messages[(language ?? "en") as keyof typeof messages]?.voice ??
  messages.en.voice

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
// Include mixed-language questions, but prefer an exact reviewed phrase over token overlap.
const normalize = (line: string) =>
  line
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim()
const variants = HELP_TOPICS.map((topic) => {
  const questions = Object.values(voiceHelp).flatMap(
    (h) => (h.topics as Record<string, HelpText>)[topic.id]!.questions
  )
  return {
    topic,
    questions: questions.map(normalize),
    words: questions.join(" "),
  }
})

function helpTopic(question: string) {
  const contextual = HELP_TOPICS.find((topic) => topic.id === question.trim())
  if (contextual) return contextual
  const normalized = normalize(question)
  const exact = variants.find((v) => v.questions.includes(normalized))
  if (exact) return exact.topic
  const named = (id: string) => HELP_TOPICS.find((topic) => topic.id === id)
  if (/\beasy ?post\b/.test(normalized)) return named("easypost")
  if (/\bglobadyme\b/.test(normalized)) return named("payment_setup")
  if (/\b(odoo|netsuite|zoho|erpnext)\b/.test(normalized)) {
    return named(
      /key|sleutel|ufunguo|secret|geheim|siri|token|setup|configure|instellen|sanidi/.test(
        normalized
      )
        ? "integration_setup"
        : "integrations"
    )
  }
  if (
    /\b(app ?keys?|app ?sleutels?|funguo za programu|ufunguo wa programu)\b/.test(
      normalized
    )
  )
    return named("app_keys")
  if (
    /\b(api ?(keys?|sleutels?)|ufunguo wa api|funguo za api)\b/.test(normalized)
  )
    return /\bsayla\b/.test(normalized) ? named("app_keys") : "clarifyKey"
  if (
    /\b(support|helpdesk|ondersteuning|human agent|huduma ya msaada)\b/.test(
      normalized
    )
  )
    return named("support")
  const terms = [
    ...new Set(
      queryTerms(question).map((t) => (t.length > 4 ? t.replace(/s$/, "") : t))
    ),
  ]
  const scores = variants.map(({ topic, words }) => ({
    topic,
    score: terms.filter((term) => matchesTerm(words, term)).length,
  }))
  const best = Math.max(...scores.map((item) => item.score))
  if (!best || (best < 2 && terms.length > 2)) return
  const matches = scores.filter((item) => item.score === best)
  return matches.length === 1 ? matches[0]!.topic : "clarify"
}

function supportEmail() {
  const email = process.env.ASSISTANT_SUPPORT_EMAIL?.trim() ?? ""
  return /^[a-z0-9][a-z0-9._+-]{0,63}@[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,63}$/i.test(
    email
  ) &&
    !email.includes("..") &&
    email.length <= 254
    ? email
    : "romeo@cotit.eu"
}

/** The server is authoritative for both the answer and the destination, even after RAG retrieval. */
export function describeHelp(
  question: string,
  permissions: string[],
  language?: string | null
): {
  topic: string | null
  allowed: boolean
  answer: string
  tools: Tool[]
  office?: string
  flow?: string
  page?: string
  clarify?: boolean
  links?: { label: string; href: string }[]
} {
  const help = helpText(language)
  const topic = helpTopic(question)
  if (!topic || typeof topic === "string")
    return {
      topic: null,
      allowed: true,
      answer: topic ? help[topic] : help.noTopic,
      ...(topic ? { clarify: true } : {}),
      tools: [] as Tool[],
    }
  const tools = topic.ops.map(runnable)
  const route = !topic.app ? topic.route?.split("#")[0] : undefined
  const routeRight = route && rightFor(route)
  const allowed =
    tools.every((tool) => tool && isToolAllowed(tool, permissions)) &&
    (!topic.roles ||
      topic.roles.some((role) => permissions.includes(`farm:${role}`))) &&
    [topic.right, routeRight].every(
      (right) =>
        !right ||
        permissions.some((p) =>
          [right, "workspace_owner", "workspace_admin"].includes(p)
        )
    )
  if (!allowed)
    return {
      topic: topic.id,
      allowed,
      answer: help.restricted,
      tools: [] as Tool[],
    }
  const text = (help.topics as Record<string, HelpText>)[topic.id]!
  const read = tools.find((tool) => tool?.risk === "read")
  const page = PAGES.find((p) => p.route === route && !p.record)?.id
  const email = topic.id === "support" ? supportEmail() : undefined
  const label =
    email ??
    (page && !topic.route?.includes("#")
      ? (voiceText(language).pages as Record<string, { name: string }>)[page]!
          .name
      : text.office)
  return {
    topic: topic.id,
    allowed,
    answer: email ? text.answer.replace("{email}", email) : text.answer,
    office: text.office,
    ...(text.flow ? { flow: text.flow } : {}),
    ...(page ? { page } : {}),
    links: [{ label, href: email ? `mailto:${email}` : `help:${topic.id}` }],
    tools: read ? discoverTools(read.id, permissions) : [],
  }
}
