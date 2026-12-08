import type { Page } from "@playwright/test"

import { mockApi, type MockReply } from "../../src/api-mock"
import { seedSession } from "../../src/session"
import { expect, expectNoHorizontalScroll, test } from "../../src/test"
import { me, role } from "./api"
import { ilundo, mlowa, villageList } from "./villages.api"

const ROLES = "/workspace/w1/farm/memberships"
const CANDIDATES = `${ROLES}/candidates`
const meta = (total: number) => ({ current_page: 1, from: total ? 1 : null, to: total || null, last_page: 1, per_page: 100, total })
const page_ = (...rows: unknown[]): MockReply => ({ body: { data: rows, meta: meta(rows.length) } })
const officer = (id: string, user: { id: string; name: string }, village: string, revoked_at: string | null = null) => ({
  id, user, role: "field_officer", village_id: village, created_at: "2026-12-01T00:00:00Z", revoked_at,
})
const salima = { id: "u2", name: "Salima Officer" }
const juma = { id: "u3", name: "Juma Mwita" }

type Sent = { key: string; body: unknown }

async function open(page: Page, routes: Record<string, MockReply>, effects: Record<string, (r: Record<string, MockReply>) => void> = {}) {
  await seedSession(page)
  await page.addInitScript(() => localStorage.setItem("ruaha360:tours-seen", JSON.stringify(["ops:u1"])))
  const all: Record<string, MockReply> = {
    "GET /farm/me": me({ name: "Omari Ops", memberships: [role("ops", null)] }),
    "GET /workspace/w1/farm/villages": villageList(ilundo, mlowa),
    [`GET ${CANDIDATES}`]: page_(
      { id: "u2", name: "Salima Officer", email: "salima@ruaha.test" },
      { id: "u3", name: "Juma Mwita", email: "juma@ruaha.test" },
    ),
    ...routes,
  }
  await mockApi(page, all)
  const sent: Sent[] = []
  await page.route("**/v1/**", async (route) => {
    const request = route.request()
    const key = `${request.method()} ${new URL(request.url()).pathname.replace(/^\/v1/, "")}`
    if (request.method() !== "GET") sent.push({ key, body: request.postDataJSON() })
    effects[key]?.(all)
    await route.fallback()
  })
  await page.goto("/ops/villages")
  return sent
}

test("each village lists its officers; revoked roles and other roles are left out", async ({ page }) => {
  await open(page, {
    [`GET ${ROLES}`]: page_(
      officer("m1", salima, "v1"),
      officer("m0", juma, "v1", "2026-12-02T00:00:00Z"),
      { ...officer("m9", juma, "v1"), role: "ops", village_id: null },
    ),
  })
  const ilu = page.locator('[data-testid="village-officer-row"][data-village="v1"]')
  const mlw = page.locator('[data-testid="village-officer-row"][data-village="v2"]')
  await expect(ilu.getByTestId("officer-chip")).toHaveCount(1)
  await expect(ilu.getByTestId("officer-chip")).toContainText("Salima Officer")
  await expect(mlw.getByTestId("officer-none")).toBeVisible()
  await expectNoHorizontalScroll(page)
})

test("ops assigns a workspace member as officer for a village", async ({ page }) => {
  const sent = await open(
    page,
    { [`GET ${ROLES}`]: page_(officer("m1", salima, "v1")), [`POST ${ROLES}`]: { status: 201, body: { data: officer("m2", juma, "v2") } } },
    { [`POST ${ROLES}`]: (r) => { r[`GET ${ROLES}`] = page_(officer("m1", salima, "v1"), officer("m2", juma, "v2")) } },
  )
  const mlw = page.locator('[data-testid="village-officer-row"][data-village="v2"]')
  await mlw.getByTestId("officer-assign-open").click()
  await mlw.getByTestId("officer-candidate").click()
  await page.getByRole("option", { name: /Juma Mwita/ }).click()
  await mlw.getByTestId("officer-assign-submit").click()

  await expect(mlw.getByTestId("officer-chip")).toContainText("Juma Mwita")
  expect(sent.find((s) => s.key === `POST ${ROLES}`)!.body).toEqual({ user_id: "u3", role: "field_officer", village_id: "v2" })
  await expectNoHorizontalScroll(page)
})

test("someone already an officer in a village is not offered again there", async ({ page }) => {
  await open(page, { [`GET ${ROLES}`]: page_(officer("m1", salima, "v1")) })
  const ilu = page.locator('[data-testid="village-officer-row"][data-village="v1"]')
  await ilu.getByTestId("officer-assign-open").click()
  await ilu.getByTestId("officer-candidate").click()
  await expect(page.getByRole("option", { name: /Juma Mwita/ })).toBeVisible()
  await expect(page.getByRole("option", { name: /Salima Officer/ })).toHaveCount(0)
})

test("ops takes an officer off a village", async ({ page }) => {
  const sent = await open(
    page,
    { [`GET ${ROLES}`]: page_(officer("m1", salima, "v1")), [`DELETE ${ROLES}/m1`]: { status: 204 } },
    { [`DELETE ${ROLES}/m1`]: (r) => { r[`GET ${ROLES}`] = page_() } },
  )
  const ilu = page.locator('[data-testid="village-officer-row"][data-village="v1"]')
  await ilu.getByRole("button", { name: "Remove Salima Officer from Ilundo" }).click()
  await expect(ilu.getByTestId("officer-none")).toBeVisible()
  expect(sent.map((s) => s.key)).toContain(`DELETE ${ROLES}/m1`)
})

test.describe("a refused grant", () => {
  test.use({ allow: { responses: [{ url: `/v1${ROLES}`, status: 403 }] } })

  test("shows the API's reason", async ({ page }) => {
    await open(page, {
      [`GET ${ROLES}`]: page_(),
      [`POST ${ROLES}`]: { status: 403, body: { message: "This action is unauthorized." } },
    })
    const ilu = page.locator('[data-testid="village-officer-row"][data-village="v1"]')
    await ilu.getByTestId("officer-assign-open").click()
    await ilu.getByTestId("officer-candidate").click()
    await page.getByRole("option", { name: /Juma Mwita/ }).click()
    await ilu.getByTestId("officer-assign-submit").click()
    await expect(ilu.getByTestId("error-state")).toBeVisible()
  })
})
