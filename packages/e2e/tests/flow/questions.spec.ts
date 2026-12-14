import { seedSession } from "../../src/session"
import { expect, expectNoHorizontalScroll, test } from "../../src/test"
import { flowApi, mockApi } from "./api"
import { k, proposeStock, scene, stockRoutes } from "./task"
import {
  fakeAgent,
  heard,
  send,
  startText,
  type Agent,
  v,
  OFFICE,
} from "./voice"
import taskNl from "../../../../apps/flow/messages/nl/task.json" with { type: "json" }
import taskSw from "../../../../apps/flow/messages/sw/task.json" with { type: "json" }
import shellNl from "../../../../apps/flow/messages/nl/shell.json" with { type: "json" }
import shellSw from "../../../../apps/flow/messages/sw/shell.json" with { type: "json" }
import voiceNl from "../../../i18n/messages/voice/nl.json" with { type: "json" }
import voiceSw from "../../../i18n/messages/voice/sw.json" with { type: "json" }

test.beforeEach(async ({ page }) => {
  await seedSession(page)
  await mockApi(page, flowApi())
})

function tool(agent: Agent, name: string, parameters: object) {
  agent.emit({
    type: "client_tool_call",
    client_tool_call: {
      tool_name: name,
      tool_call_id: `call-${agent.sent.length}-${name}`,
      parameters,
      expects_response: true,
    },
  })
}

test("one question at a time, verified choices, keyboard, back and one submission", async ({
  page,
}) => {
  const agent = await fakeAgent(page)
  const confirms = await stockRoutes(page)
  await page.goto("/")
  await startText(page)
  await send(page, "Update honey HNY-500")
  await heard(agent, "Update honey HNY-500")
  agent.call("products_list")
  await expect.poll(agent.results).toBe(1)
  tool(agent, "ask_flow_questions", {
    questions_json: JSON.stringify([
      {
        question: "Which product?",
        resource: "products",
        ids: ["invented", "p-250"],
      },
      { question: "Which adjustment?", choices: "stock_change" },
      { question: "How many?" },
    ]),
  })
  const card = scene(page).getByRole("form")
  await expect(card).toContainText("Question 1 of 3")
  await expect(card).not.toContainText("Which adjustment?")
  await expect(card.getByRole("radio")).toHaveCount(3)
  const first = card.getByRole("radio").first()
  await expect(first).toHaveAccessibleName(
    /500g.*Recommended.*Matches your request/
  )
  await expect(first).not.toBeChecked()
  await first.focus()
  await page.keyboard.press("Space")
  await page.keyboard.press("ArrowDown")
  await expect(card.getByRole("radio", { name: /250g/ })).toBeChecked()
  await page.keyboard.press("ArrowUp")
  await expect(first).toBeChecked()
  const next = card.getByRole("button", { name: k.clarify.next })
  await next.click()
  await expect(card).toContainText("Question 2 of 3")
  await card.getByRole("radio", { name: k.clarify.types.set }).check()
  await card.getByRole("button", { name: k.clarify.back }).click()
  await expect(first).toBeChecked()
  await next.click()
  await expect(
    card.getByRole("radio", { name: k.clarify.types.set })
  ).toBeChecked()
  await next.click()
  const submit = card.getByRole("button", { name: k.clarify.submit })
  await expect(submit).toBeDisabled()
  await card.getByLabel(k.clarify.answer).fill("120")
  await expectNoHorizontalScroll(page)
  await submit.dblclick()
  await heard(
    agent,
    "1. Raw Honey 500g (HNY-500)\n2. Set total quantity\n3. 120"
  )
  await expect(card).toHaveCount(0)
  expect(agent.sent.filter((e) => e.type === "user_message")).toHaveLength(2)
  expect(confirms).toHaveLength(0)
})

test("setup, period and display choices only send answers, never execute tools", async ({
  page,
}) => {
  const agent = await fakeAgent(page)
  await page.goto("/")
  await startText(page)
  await send(page, "Show shipping activity")
  await heard(agent, "Show shipping activity")
  tool(agent, "ask_flow_questions", {
    questions_json: JSON.stringify([
      { question: "Which setup?", choices: "setup" },
      { question: "Which period?", choices: "date_range" },
      { question: "What format?", choices: "output" },
    ]),
  })
  const card = scene(page).getByRole("form")
  for (const name of [k.clarify.easyPost, "This week", "Show as chart"]) {
    await card.getByRole("radio", { name }).check()
    await card
      .getByRole("button", {
        name: name === "Show as chart" ? k.clarify.submit : k.clarify.next,
      })
      .click()
  }
  await heard(agent, "1. EasyPost shipping\n2. This week\n3. Show as chart")
  expect(agent.results()).toBe(1)
})

test("requesting changes cancels the exact review once before returning to the composer", async ({
  page,
}) => {
  const agent = await fakeAgent(page)
  const confirms = await stockRoutes(page)
  await proposeStock(page, agent, 125)
  await scene(page).getByRole("button", { name: v.requestChanges }).dblclick()
  await expect(page.locator("[data-withdrawn]")).toBeVisible()
  await expect(page.getByLabel(v.message)).toBeFocused()
  expect(confirms).toMatchObject([{ ticket: "stock-125", decision: "cancel" }])
  expect(agent.sent.filter((e) => e.type === "user_message")).toHaveLength(0)
})

test("discover page links are deduplicated and warn before opening a new tab", async ({
  page,
}) => {
  const agent = await fakeAgent(page)
  await page.route("**/api/voice/tools", (route) =>
    route.fulfill({
      json: {
        status: "completed",
        links: [
          { label: "Orders", href: "/orders" },
          { label: "Orders again", href: "/orders" },
          { label: "Bad", href: "https://evil.test" },
          { label: "Shipping", href: "help:easypost" },
          { label: "Support", href: "mailto:romeo@cotit.eu" },
          { label: "Untrusted", href: "mailto:other@example.test" },
        ],
      },
    })
  )
  await page.goto("/")
  await startText(page)
  tool(agent, "discover_genesy_tools", { query: "Orders" })
  const links = page.locator('[data-role="link"]')
  await expect(links).toHaveCount(3)
  const orders = links.filter({ hasText: "Orders" })
  await expect(orders).toHaveAttribute("href", `${OFFICE}/orders`)
  await expect(orders).toHaveAttribute("target", "_blank")
  await expect(orders).toHaveAttribute("rel", "noopener noreferrer")
  await expect(orders).toContainText(v.newTab)
  await expect(links.filter({ hasText: "Shipping" })).toHaveAttribute(
    "href", `${OFFICE}/settings/shipping#shipping-easypost`
  )
  const support = links.filter({ hasText: "Support" })
  await expect(support).toHaveAttribute("href", "mailto:romeo@cotit.eu")
  await expect(support).not.toHaveAttribute("target", "_blank")
  await expect(support).not.toContainText(v.newTab)
  await expectNoHorizontalScroll(page)
})

for (const [locale, task, shell, voice] of [
  ["nl", taskNl.task, shellNl.shell, voiceNl.voice],
  ["sw", taskSw.task, shellSw.shell, voiceSw.voice],
] as const) {
  test(`${locale} question and review controls fit`, async ({
    page,
    baseURL,
    context,
  }) => {
    await context.addCookies([
      { name: "NEXT_LOCALE", value: locale, url: baseURL! },
    ])
    const agent = await fakeAgent(page)
    await stockRoutes(page)
    await page.goto("/")
    await page
      .getByRole("button", { name: shell.typeInstead, exact: true })
      .click()
    await expect(page.locator("[data-phase]")).toHaveAttribute(
      "data-phase",
      "live"
    )
    await expect(page.getByRole("button", { name: voice.addFiles })).toBeVisible()
    await page.getByLabel(voice.message).fill("Honey")
    await page.getByRole("button", { name: voice.send, exact: true }).click()
    await heard(agent, "Honey")
    tool(agent, "ask_flow_questions", {
      questions_json: JSON.stringify([
        { question: task.clarify.adjust, choices: "stock_change" },
      ]),
    })
    const card = scene(page).getByRole("form")
    await card.getByLabel(task.clarify.other).fill("120")
    await card.getByRole("button", { name: task.clarify.submit }).click()
    await heard(agent, "120")
    agent.call("stock_set_levels", {
      path: { product: "p-500" },
      body: { warehouses: [{ warehouse_id: "wh-main", stock_lvl: 120 }] },
    })
    await expect(
      scene(page).getByRole("button", { name: voice.requestChanges })
    ).toBeVisible()
    await expect(
      scene(page).getByRole("button", { name: voice.approve })
    ).toBeVisible()
    await expectNoHorizontalScroll(page)
  })
}
