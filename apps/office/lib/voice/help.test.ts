import { existsSync, readFileSync, readdirSync } from "node:fs"
import { join } from "node:path"
import { describe, expect, it, vi } from "vitest"
import { localPages } from "../../../flow/lib/business"
import modules from "../../../../packages/i18n/messages/voice/help/modules.json"
import catalog from "./catalog.generated.json"
import { voiceHelp } from "@sayla/i18n/voice"
import { HELP_DESTINATIONS, HELP_TOPICS } from "@sayla/voice/lib/help"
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

  it("every protected topic has a catalog operation, route right, explicit right or Field role", () => {
    for (const topic of HELP_TOPICS.filter(
      (t) =>
        !t.ops.length &&
        ![
          "office",
          "history",
          "flow_explore",
          "shop_checkout",
          "shop_passport",
          "landing",
          "support",
        ].includes(t.id)
    ))
      expect(
        topic.roles?.length ||
          topic.right ||
          rightFor(topic.route?.split("#")[0] ?? ""),
        topic.id
      ).toBeTruthy()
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
  it.each([
    "Where do I set up my Sayla API key?",
    "Waar vind ik mijn Sayla API-sleutel?",
    "Ninaweza kupata wapi ufunguo wa API wa Sayla?",
  ])("recognizes a named Sayla credential in %s", (question) => {
    expect(describeHelp(question, owner).topic).toBe("app_keys")
  })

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

const apps = join(__dirname, "../../..")
describe("guide coverage", () => {
  it("assigns every localized topic to exactly one managed module", () => {
    expect(Object.values(modules).flat().sort()).toEqual(
      HELP_TOPICS.map((t) => t.id).sort()
    )
    for (const help of Object.values(voiceHelp)) {
      expect(Object.keys(help.summaries).sort()).toEqual(
        Object.keys(modules).sort()
      )
      for (const text of Object.values(help.summaries))
        expect(text.trim()).not.toBe("")
    }
  })

  it("requires a guide or reviewed exclusion for every static page", () => {
    // Dynamic records need authorized lookups. The list below covers static screens only.
    const workflows = [
      "access",
      "bank-changes",
      "credit",
      "dispatch",
      "fx-rates",
      "ic-bills",
      "ic-orders",
      "in-transit",
      "intercompany",
      "items",
      "replenishment",
      "returns",
      "vendors",
    ].map((name) => "/integrations/" + name)
    const excluded = {
      office: [
        // Entry points, system states, preview and secure handoffs.
        "/accept-invitation",
        "/login",
        "/offline",
        "/sso",
        "/unsubscribe",
        "/design/overview",
        "/voice",
        "/voice/secure",
        "/mcp",
        "/till",
        "/supply",
        // Use the parent guide for creation, import and setup forms.
        "/accounting/journals/new",
        "/purchase-returns/new",
        "/purchases/new",
        "/sales-returns/new",
        "/settings/imports/new",
        "/settings/imports/opening",
        "/settings/taxes/new",
        "/supplier-bills/new",
        "/supplier-payments/new",
        // Specialist reports/configuration and workflows have no reviewed steps yet.
        "/accounting/accounts",
        "/accounting/cash",
        "/accounting/exceptions",
        "/accounting/opening",
        "/accounting/periods",
        "/accounting/setup",
        "/products/categories",
        "/settings/integrations/entities",
        "/stock/valuation",
        "/supply/corrections",
        ...workflows,
      ],
      flow: [
        // Alternate hosts, previews, and equivalent Office guides.
        ...localPages,
        "/business",
        "/accounting/opening",
        "/dashboard",
        "/glass",
        "/login",
        "/storefront",
        "/storefront/preview",
        "/approvals/purchases",
        "/imports/products",
        "/imports/products/fields",
        "/workflows",
        "/integrations/workflows",
        "/integrations/incidents",
        "/integrations/stock",
        "/integrations/matching",
        ...workflows,
      ],
      field: [
        // Session routing and feature-gated equipment requests.
        "/",
        "/login",
        "/no-access",
        "/select-role",
        "/set-password",
        "/farm",
        "/farm/equipment",
        "/farm/requests",
        "/ops/catalogue",
        "/ops/requests",
        // Specialist workflows need their own role and consent review before publication.
        "/farm/opportunities",
        "/farm/passbook",
        "/officer/people",
        "/officer/redeem",
        "/officer/verify",
        "/ops/buyers",
        "/ops/crops",
        "/ops/supply-links",
        "/ops/surveys",
        "/ops/surveys/redemptions",
        "/ops/tower",
        "/ops/tower/energy",
        "/ops/tower/market",
        "/ops/tower/quality",
        "/ops/villages",
      ],
      // Entry, device setup and manager-only cash adjustments stay on the till.
      till: ["/", "/login", "/offline", "/setup", "/drawer/adjust"],
      // Public editorial and merchant contact pages, cart and checkout via shop guide.
      shop: [
        "/",
        "/about",
        "/cart",
        "/checkout",
        "/contact",
        "/faq",
        "/stories",
        "/suppliers",
      ],
      // Localized versions of the same page.
      landing: ["/nl", "/sw"],
    }
    const field = readFileSync(join(apps, "field/src/routeTree.gen.ts"), "utf8")
    for (const [app, exceptions] of Object.entries(excluded)) {
      const routes =
        app === "field"
          ? [...field.matchAll(/fullPath: '([^'$]+)'/g)].map(
              (m) => m[1]!.replace(/\/$/, "") || "/"
            )
          : readdirSync(join(apps, app, "app"), {
              recursive: true,
              encoding: "utf8",
            })
              .filter(
                (file) => file.endsWith("page.tsx") && !file.includes("[")
              )
              .map(
                (file) =>
                  "/" +
                  file
                    .split("/")
                    .slice(0, -1)
                    .filter((part) => !part.startsWith("("))
                    .join("/")
              )
      const covered = new Set(
        Object.values(HELP_DESTINATIONS)
          .filter((d) => d.app === app)
          .map((d) => d.path.split("#")[0])
      )
      expect(
        [...new Set(routes)].filter((route) => !covered.has(route)).sort(),
        app
      ).toEqual(exceptions.sort())
    }
  })

  it("links only to real static pages and existing fragment IDs", () => {
    expect(Object.keys(HELP_DESTINATIONS)).toHaveLength(HELP_TOPICS.length - 1)
    for (const [id, { app, path }] of Object.entries(HELP_DESTINATIONS)) {
      expect(path, id).toMatch(/^\/(?:[a-z-]+(?:\/[a-z-]+)*)?(?:#[a-z-]+)?$/)
      const [route, fragment] = path.split("#")
      if (app === "field") {
        const router = readFileSync(
          join(apps, "field/src/routeTree.gen.ts"),
          "utf8"
        )
        expect(router, id).toContain(`'${route}'`)
        continue
      }
      const group = {
        office: "(app)",
        flow: "(app)",
        till: "(till)",
        shop: "",
        landing: "(en)",
      }[app]
      const page = join(apps, app, "app", group, route!, "page.tsx")
      expect(existsSync(page), id).toBe(true)
      if (fragment) {
        const source =
          app === "landing"
            ? join(apps, "landing/components/journey.tsx")
            : page
        expect(readFileSync(source, "utf8"), id).toContain(`id="${fragment}"`)
      }
    }
  })
})

describe("guide access and ambiguity", () => {
  it("keeps shipping credentials separate from app keys and never returns setup tools", () => {
    expect(HELP_DESTINATIONS.easypost).toEqual({
      app: "office",
      path: "/settings/shipping#shipping-easypost",
    })
    for (const question of [
      "Where does my Easy Post API key go?",
      "EasyPost sleutel",
      "ufunguo wa EasyPost",
    ]) {
      expect(describeHelp(question, owner)).toMatchObject({
        topic: "easypost",
        links: [{ href: "help:easypost" }],
        tools: [],
      })
      expect(describeHelp(question, ["integration.view"])).toEqual({
        topic: "easypost",
        allowed: false,
        answer: voiceHelp.en.restricted,
        tools: [],
      })
    }
    expect(describeHelp("How do I get app keys?", owner).topic).toBe("app_keys")
    for (const question of [
      "API key",
      "API-sleutel",
      "ufunguo wa API",
      "invoice",
    ]) {
      const result = describeHelp(question, owner)
      expect(result).toMatchObject({ topic: null, clarify: true, tools: [] })
      expect(result).not.toHaveProperty("links")
    }
  })

  it("requires the destination and operation grants and never treats Office admins as farmers", () => {
    expect(
      describeHelp("Where do I set the Odoo API key?", ["integration.view"])
        .allowed
    ).toBe(false)
    expect(
      describeHelp("Where do I set the Odoo API key?", [
        "integration.view",
        "integration.manage",
      ])
    ).toMatchObject({
      topic: "integration_setup",
      tools: [],
      links: [{ href: "help:integration_setup" }],
    })
    expect(describeHelp("till_pair", ["cashregister.list"]).allowed).toBe(false)
    expect(describeHelp("till_pair", ["cashregister.update"]).allowed).toBe(
      false
    )
    expect(
      describeHelp("till_pair", ["cashregister.update", "cashregister.list"])
        .allowed
    ).toBe(true)
    expect(describeHelp("field_register", owner).allowed).toBe(false)
    expect(describeHelp("field_register", ["farm:field_officer"]).allowed).toBe(
      true
    )
    expect(describeHelp("field_demand", ["farm:field_officer"]).allowed).toBe(
      false
    )
    expect(
      describeHelp("field_demand", ["farm:ops"]).tools.map((t) => t.id)
    ).toEqual(["farm_market_demands_list"])
    expect(describeHelp("field_farm", ["farm:admin"]).allowed).toBe(false)
    expect(describeHelp("field_farm", ["farm:farmer"]).allowed).toBe(true)
  })

  it("validates a single support address and rejects mail headers and query strings", () => {
    try {
      for (const address of [
        "invalid",
        "attacker@example.org?bcc=other",
        "email@example.org\r\nBcc:x@example.org",
        "care@example.org",
      ]) {
        vi.stubEnv("ASSISTANT_SUPPORT_EMAIL", address)
        const expected =
          address === "care@example.org" ? address : "romeo@cotit.eu"
        const result = describeHelp("support", [], "sw")
        expect(result.links).toEqual([
          { label: expected, href: `mailto:${expected}` },
        ])
        expect(result.answer).toContain(expected)
      }
    } finally {
      vi.unstubAllEnvs()
    }
  })
})
