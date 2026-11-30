import { describe, expect, it } from "vitest"
import catalog from "./catalog.generated.json"
import { voiceHelp } from "@verzo/i18n/voice"
import { HELP_TOPICS } from "@verzo/voice/lib/help"
import { describeHelp } from "./capabilities.server"
import { rightFor } from "../routes"

const ops = new Map(catalog.map((op) => [op.id, op]))
const owner = ["workspace_owner"]
const opId = /\b[a-z]+(_[a-z]+)+\b/
type Text = {
  questions: string[]
  answer: string
  office: string
  flow?: string
}
const topicsIn = (lang: "en" | "nl" | "sw") =>
  voiceHelp[lang].topics as Record<string, Text>

describe("help registry", () => {
  it("ids are unique and every op is executable in the voice catalog", () => {
    expect(new Set(HELP_TOPICS.map((t) => t.id)).size).toBe(HELP_TOPICS.length)
    for (const topic of HELP_TOPICS)
      for (const id of topic.ops) {
        const op = ops.get(id)
        expect(op?.disposition, `${topic.id} → ${id}`).toBe("execute")
        expect(op, `${topic.id} → ${id}`).not.toHaveProperty(
          "availability",
          "unavailable"
        )
      }
  })

  it("a topic without voice ops names the right that decides access", () => {
    for (const topic of HELP_TOPICS.filter(
      (t) => !t.ops.length && t.id !== "history"
    ))
      expect(topic.right ?? rightFor(topic.route ?? ""), topic.id).toBeTruthy()
  })

  it.each(["en", "nl", "sw"] as const)(
    "has short, plain %s text for every topic",
    (lang) => {
      const help = voiceHelp[lang]
      expect(help.restricted).toBeTruthy()
      expect(help.noTopic).toBeTruthy()
      expect(Object.keys(help.topics).sort()).toEqual(
        HELP_TOPICS.map((t) => t.id).sort()
      )
      for (const [id, text] of Object.entries(topicsIn(lang))) {
        expect(text.questions.length, id).toBeGreaterThanOrEqual(3)
        expect(
          text.answer.match(/[.!?](\s|$)/g)?.length ?? 1,
          id
        ).toBeLessThanOrEqual(3)
        expect(text.office, id).toBeTruthy()
        const all = [
          ...text.questions,
          text.answer,
          text.office,
          text.flow ?? "",
        ]
        for (const line of all) {
          expect(line, id).not.toMatch(opId)
          expect(line, id).not.toMatch(/\bverzo\b/i)
        }
      }
    }
  )
})

describe("describeHelp", () => {
  it.each(["en", "nl", "sw"] as const)(
    "matches each %s question variant to its own topic",
    (lang) => {
      const wrong = Object.entries(topicsIn(lang)).flatMap(([id, text]) =>
        text.questions
          .map((q) => [q, describeHelp(q, owner, lang).topic] as const)
          .filter(([, got]) => got !== id)
          .map(([q, got]) => `${id}: "${q}" → ${got}`)
      )
      expect(wrong).toEqual([])
    }
  )

  it("answers in the user's language with the Office path and Flow phrase", () => {
    const help = describeHelp("how do I email an invoice?", owner, "nl")
    expect(help).toMatchObject({
      topic: "email_invoice",
      allowed: true,
      answer: topicsIn("nl").email_invoice!.answer,
      office: topicsIn("nl").email_invoice!.office,
      page: "invoices",
    })
  })

  it("tells a member without the right to ask an admin, with no steps", () => {
    const help = describeHelp(
      "how do I email an invoice?",
      ["invoice.list"],
      "en"
    )
    expect(help).toEqual({
      topic: "email_invoice",
      allowed: false,
      answer: voiceHelp.en.restricted,
      tools: [],
    })
  })

  it("uses the screen's right for an Office-only topic", () => {
    const q = "how do I make a purchase order?"
    expect(describeHelp(q, ["purchaseorder.list"], "en").allowed).toBe(true)
    expect(describeHelp(q, ["order.list"], "en").allowed).toBe(false)
  })

  it("bundles the live read so a how-to plus number needs no second search", () => {
    const help = describeHelp(
      "how do I see unpaid invoices and how many are there?",
      owner,
      "en"
    )
    expect(help.topic).toBe("open_invoices")
    expect(help.tools.map((t) => t.id)).toEqual(["invoices_list"])
  })

  it("offers no business tool for a how-to about a change", () => {
    expect(
      describeHelp("how do I record a payment?", owner, "en").tools
    ).toEqual([])
  })

  it("says plainly when no topic fits", () => {
    expect(
      describeHelp("what's the weather in Arusha tomorrow", owner, "en")
    ).toEqual({
      topic: null,
      allowed: true,
      answer: voiceHelp.en.noTopic,
      tools: [],
    })
  })

  it.each(["en", "nl", "sw"] as const)(
    "never claims a live NetSuite or Odoo integration (%s)",
    (lang) => {
      const text = topicsIn(lang).integrations!
      const help = describeHelp(text.questions[0]!, owner, lang)
      expect(help.topic).toBe("integrations")
      expect(
        `${help.answer} ${"office" in help ? help.office : ""}`
      ).not.toMatch(
        /\b(is|are|zijn|is er|imeunganishwa|zimeunganishwa) (live|connected|verbonden|running)\b/i
      )
    }
  )
})
