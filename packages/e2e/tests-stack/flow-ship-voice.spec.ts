import { execFileSync } from "node:child_process"
import type { APIRequestContext, Page } from "@playwright/test"

import { recordLinks } from "../../../apps/office/lib/voice/links"
import { failureReason } from "../../voice/src/lib/client-contract"
import { resultView } from "../../voice/src/lib/views"
import { apiAs, container, cred, expect, loginFlow, test, unique, urls, type Api } from "../src/stack"
import { expectNoHorizontalScroll } from "../src/test"
import { receipt, scene } from "../tests/flow/task"
import { fakeAgent, v, type Agent } from "../tests/flow/voice"
import { fakeFlowTransport } from "./flow-voice"

// REAL API for the order, Flow, its login, quote, buy, void and the shipments read, against
// SHIPPING_PROVIDER=fake. SIMULATED only the voice side: the browser's /api/voice calls answered
// here as Office does (reads with resultView(), the approval with the exact request).

const ACTION = "0193f6b0-1c2d-7e3f-8a9b-5c5c5c5c5c5c"

type Order = { id: string; number: string; warehouse_id: string }
type Reply = { status: number; body: { data?: Record<string, unknown>; message?: string } }

/** An open order of 2 jars for a US customer; `weighed: false` leaves the product without a weight. */
async function openOrder(owner: Api, weighed = true) {
  // The AFM workspace is shared by specs (one sets a refused key): connect the fake EasyPost here.
  await owner.post(owner.ws("/settings"), { integrations: { shipping: { easypost: { api_key: "fake_e2e_flow_key" } } } })
  const tag = unique()
  const { product_id: product } = await owner.post<{ product_id: string }>(owner.ws("/products"), {
    name: `e2e ship jar ${tag}`,
    price: "5.00",
    has_stock: true,
    ...(weighed ? { weight: "0.45", hs_code: "0409.00", country_of_origin: "TZ" } : {}),
  })
  const { relation_id } = await owner.post<{ relation_id: string }>(owner.ws("/relations"), {
    type: "business",
    company_name: `e2e ship customer ${tag}`,
    contact: { first_name: "Ada", last_name: `Miller ${tag}`, email: `ship-${tag}@example.test` },
    addresses: [
      { address: "Market St", house_number: "1", zipcode: "80202", city: "Denver", state: "CO", country: "US", type: "billing", main_address: true },
    ],
  })
  const { order_id: id } = await owner.post<{ order_id: string }>(owner.ws("/orders"), {
    relation_id,
    lines: [{ product_id: product, quantity: "2" }],
  })
  const order = await owner.get<Order>(owner.ws(`/orders/${id}`))
  // Ship-from is the order's warehouse; the seed gives it no address.
  const warehouse = await owner.get<{ name: string }>(owner.ws(`/warehouses/${order.warehouse_id}`))
  await owner.post(owner.ws(`/warehouses/${order.warehouse_id}`), {
    name: warehouse.name,
    location: { address: "Wynkoop St", house_number: "1701", zipcode: "80202", city: "Denver", state: "CO", country: "US" },
  })
  await owner.post(owner.ws(`/products/${product}/set-stock-levels`), {
    warehouses: [{ warehouse_id: order.warehouse_id, stock_lvl: "10.00", reason: "e2e" }],
  })
  await owner.post(owner.ws(`/orders/${id}/confirm`))
  // shortcut: the quote reads its ship-to only from web-order customer details (orders.customer),
  // so this test's own Office order gets them; drop once Office orders ship to the relation's address.
  const customer = JSON.stringify({
    name: `Ada Miller ${tag}`,
    email: `ship-${tag}@example.test`,
    shipping_address: { line1: "1 Market St", city: "Denver", state: "CO", postal_code: "80202", country: "US" },
  })
  execFileSync("docker", ["exec", container, "psql", "-U", "postgres", "-d", "genesy", "-qAtc",
    `UPDATE orders SET customer = '${customer}'::jsonb WHERE id = '${id}'`])
  return order
}

/** What Office does for Flow: every business call goes to the real API. */
function office(page: Page, request: APIRequestContext, owner: Api, order: Order) {
  const auth = { Authorization: `Bearer ${owner.token}` }
  const api = (path: string) => `${urls.api}/v1${owner.ws(`/orders/${order.id}${path}`)}`
  const real = async (call: () => Promise<{ status(): number; json(): Promise<unknown> }>): Promise<Reply> => {
    const res = await call()
    return { status: res.status(), body: (await res.json().catch(() => ({}))) as Reply["body"] }
  }
  let shipment = ""
  let quote: Record<string, unknown> | undefined
  const confirms: { decision?: string }[] = []
  const answers: Reply[] = []
  const review = (operationId: string, summary: string, code: string, changes: unknown) => ({
    status: "requires_confirmation",
    data: { actionId: ACTION },
    review: {
      ticket: `stack-ship-${unique()}`,
      operationId,
      method: "POST",
      summary,
      confirmationCode: code,
      confirmationPhrase: `Confirm action ${code}`,
      target: "shipments",
      details: { target: { order: order.id, shipment }, record: { type: "Order", label: order.number }, changes },
      expiresAt: new Date(Date.now() + 10 * 60_000).toISOString(),
    },
  })
  const pending: { op?: string; body?: unknown } = {}
  return {
    confirms,
    answers,
    install: async () => {
      await page.route("**/api/voice/readiness", (route) => route.fulfill({ json: { enabled: true, ready: true } }))
      await fakeFlowTransport(page)
      await page.route("**/api/voice/tools", async (route) => {
        const sent = route.request().postDataJSON() as { command?: string; operationId?: string; arguments?: { body?: unknown } }
        if (sent.command !== "execute") return route.fulfill({ json: { status: "completed", data: [] } })
        if (sent.operationId === "shipping_quote") {
          const r = await real(() => request.post(api("/shipping/quote"), { headers: auth, data: {} }))
          answers.push(r)
          // Office's refusal for a read: the reason for the screen, the API's words for the agent.
          if (r.status !== 200)
            return route.fulfill({
              json: { status: "failed", data: r.body, reason: failureReason(r.status), httpStatus: r.status, message: r.body.message ?? "The request was refused." },
            })
          quote = r.body.data!
          shipment = String(quote.shipment_id)
          return route.fulfill({ json: { status: "completed", data: r.body, view: resultView("shipping_quote", r.body) } })
        }
        if (sent.operationId === "shipments_list") {
          const r = await real(() => request.get(api("/shipments"), { headers: auth }))
          return route.fulfill({ json: { status: "completed", data: r.body, view: resultView("shipments_list", r.body) } })
        }
        if (sent.operationId === "shipments_buy_label") {
          const post = quote!.post_review as { review_fingerprint: string; accounting_date: string }
          pending.op = "buy"
          pending.body = {
            client_ref: crypto.randomUUID(),
            expected_version: quote!.shipment_version,
            payload: { quote_rate_id: quote!.recommended_rate_id, accounting_date: post.accounting_date, review_fingerprint: post.review_fingerprint },
          }
          return route.fulfill({ json: review("shipments_buy_label", "Buy the carrier label and post the shipment", "778899", pending.body) })
        }
        pending.op = "void"
        // The shipment's version as the buy left it.
        const bought = answers.at(-1)?.body.data as { version?: number } | undefined
        pending.body = { client_ref: crypto.randomUUID(), expected_version: bought?.version, payload: { reason: "Wrong box" } }
        return route.fulfill({ json: review("shipments_void_label", "Void the carrier label", "334455", pending.body) })
      })
      await page.route("**/api/voice/confirm", async (route) => {
        const sent = route.request().postDataJSON() as { decision?: string }
        confirms.push(sent)
        if (sent.decision !== "approve") return route.fulfill({ json: { status: "cancelled" } })
        const path = `/shipments/${shipment}/label${pending.op === "void" ? "/void" : ""}`
        const r = await real(
          () => request.post(api(path), { headers: { ...auth, "Idempotency-Key": `voice-${unique()}` }, data: pending.body })
        )
        answers.push(r)
        const links = recordLinks({ write: true, path: owner.ws(`/orders/${order.id}${path}`) }, r.body)
        return route.fulfill({
          json: r.status === 200
            ? { status: "completed", actionId: ACTION, data: r.body, links }
            : { status: "failed", reason: "conflict", actionId: ACTION },
        })
      })
    },
  }
}

/** The conversation: Ship on the row says "Ship order <number>"; the agent quotes it. */
async function ship(page: Page, order: Order) {
  const agent = await fakeAgent(page, (text, a: Agent) => {
    if (text.includes(order.number)) a.call("shipping_quote", { path: { order: order.id }, body: {} })
  })
  // The row's ask opens the conversation itself (as the Restock step does).
  await page.goto(`${urls.flow}/scenes/orders`)
  await page.locator(`[data-row="${order.id}"]`).getByRole("button", { name: `Ship ${order.number}` }).click()
  return agent
}

const result = (page: Page) => page.getByRole("log").first().locator("[data-inline-result]").last()

for (const [label, viewport] of [
  ["phone 375", { width: 375, height: 812 }],
  ["desktop 1280", { width: 1280, height: 800 }],
] as const) {
  test.describe(label, () => {
    test.use({ viewport })

    test("Ship on the order row asks Verzo to ship that order by number; nothing is bought from the row", async ({ page, request }) => {
      const who = cred("office (AFM)", "owner")
      const owner = await apiAs(request, who)
      const order = await openOrder(owner)
      await loginFlow(page, who)
      const voice = office(page, request, owner, order)
      await voice.install()
      const asked: string[] = []
      await fakeAgent(page, (text) => void asked.push(text))
      await page.goto(`${urls.flow}/scenes/orders`)
      await page.locator(`[data-row="${order.id}"]`).getByRole("button", { name: `Ship ${order.number}` }).click()
      await expect.poll(() => asked).toEqual([`Ship order ${order.number}`])
      expect(voice.answers).toHaveLength(0)
      expect(voice.confirms).toHaveLength(0)
      await expectNoHorizontalScroll(page)
    })

    test("ship order: quote card, approve the buy, receipt names the label; where is it reads tracking", async ({ page, request }) => {
      const who = cred("office (AFM)", "owner")
      const owner = await apiAs(request, who)
      const order = await openOrder(owner)
      await loginFlow(page, who)
      const voice = office(page, request, owner, order)
      await voice.install()
      const agent = await ship(page, order)
      // The quote: recommended carrier, its price and the margin, as the API gave them.
      // On failure, the API's own quote reply is the message.
      await expect.poll(() => voice.answers.length).toBe(1)
      await expect(result(page), JSON.stringify(voice.answers[0]).slice(0, 500)).toContainText("USPS GroundAdvantage")
      await expect(result(page)).toContainText("$5.20")
      await expect(result(page)).toContainText(v.results.totals.margin)
      agent.call("shipments_buy_label", { path: { order: order.id }, body: {} })
      await expect(scene(page)).toContainText("Confirm action 778899")
      expect(voice.confirms).toHaveLength(0)
      await scene(page).getByRole("button", { name: v.approve }).click()
      await expect(receipt(page)).toBeVisible()
      expect(voice.confirms).toEqual([expect.objectContaining({ decision: "approve" })])
      const label = voice.answers.at(-1)!.body.data!.label as { carrier: string; tracking_code: string }
      // Named by carrier and tracking code; its Office href needs OFFICE_PUBLIC_URL, unset in the stack.
      await expect(receipt(page).getByRole("link", { name: `${label.carrier} ${label.tracking_code}` })).toBeVisible()
      // "Where is order …": the newest labelled shipment, its status and tracking page.
      agent.call("shipments_list", { path: { order: order.id } })
      const tracking = result(page)
      await expect(tracking.getByRole("link", { name: label.tracking_code })).toHaveAttribute("href", /^https:\/\//)
      await expectNoHorizontalScroll(page)
    })

    test("void needs its own approval; cancelling leaves the label as bought", async ({ page, request }) => {
      const who = cred("office (AFM)", "owner")
      const owner = await apiAs(request, who)
      const order = await openOrder(owner)
      await loginFlow(page, who)
      const voice = office(page, request, owner, order)
      await voice.install()
      const agent = await ship(page, order)
      await expect(result(page)).toContainText("USPS GroundAdvantage")
      agent.call("shipments_buy_label", { path: { order: order.id }, body: {} })
      await scene(page).getByRole("button", { name: v.approve }).click()
      await expect(receipt(page)).toBeVisible()
      agent.call("shipments_void_label", { path: { order: order.id }, body: {} })
      await expect(scene(page)).toContainText("Confirm action 334455")
      await scene(page).getByRole("button", { name: v.cancel, exact: true }).click()
      await expect.poll(() => voice.confirms.length).toBe(2)
      expect(voice.confirms[1]).toEqual(expect.objectContaining({ decision: "cancel" }))
      // Only the buy reached the API; the label stays bought.
      expect(voice.answers.filter((a) => a.body.data?.label)).toHaveLength(1)
      expect((voice.answers.at(-1)!.body.data!.label as { status: string }).status).toBe("purchased")
      await expectNoHorizontalScroll(page)
    })

    test("a product without a weight: the quote is refused in plain words and nothing is bought", async ({ page, request }) => {
      const who = cred("office (AFM)", "owner")
      const owner = await apiAs(request, who)
      const order = await openOrder(owner, false)
      await loginFlow(page, who)
      const voice = office(page, request, owner, order)
      await voice.install()
      const agent = await ship(page, order)
      await expect.poll(() => voice.answers.length).toBe(1)
      const refused = voice.answers[0]!
      expect(refused.status).toBe(422)
      // The screen says it in plain words (no status code); the agent gets the API's own reason.
      await expect(page.getByText(v.requestErrors.invalid)).toBeVisible()
      await expect.poll(() => agent.results()).toBe(1)
      const told = JSON.stringify(agent.sent.find((e) => e.type === "client_tool_result"))
      expect(told).toContain(refused.body.message!.slice(0, 40))
      await expect(page.getByRole("log").first()).not.toContainText("422")
      await expect(receipt(page)).toHaveCount(0)
      expect(voice.confirms).toHaveLength(0)
      await expectNoHorizontalScroll(page)
    })
  })
}
