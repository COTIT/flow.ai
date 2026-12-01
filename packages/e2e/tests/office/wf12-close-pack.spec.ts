import { expectNoRawValues } from "../../src/test"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-12 group close pack against the mocked API. Shapes from contracts.md §16.11 (Sample data).

const HQ = {
  id: "e1",
  connection_id: "k1",
  provider: "odoo",
  scope_ref: "1",
  legal_name: "HQ Inc",
  functional_currency_ref: "USD",
  status: "active",
}
const MFG = {
  ...HQ,
  id: "e2",
  connection_id: "k2",
  provider: "erpnext",
  scope_ref: "Mfg Ltd",
  legal_name: "Mfg Ltd",
  functional_currency_ref: "KES",
}
const CASH = {
  id: "a1",
  code: "1000",
  name: "Cash",
  class: "asset",
  active: true,
}
const pack = {
  id: "p1",
  group_run_id: "g1",
  period_end: "2026-10-31",
  status: "collecting",
  run_status: "partial",
  label: "management pack; not audited consolidation",
  sources: [
    {
      entity_id: "e1",
      entity_label: "HQ Inc",
      status: "succeeded",
      reason: null,
      as_of: "2026-11-01T08:00:00Z",
    },
    {
      entity_id: "e2",
      entity_label: "Mfg Ltd",
      status: "succeeded",
      reason: null,
      as_of: "2026-11-01T08:01:00Z",
    },
  ],
  entities: [
    {
      entity_id: "e1",
      entity_label: "HQ Inc",
      status: "fetched",
      as_of: "2026-11-01T08:00:00Z",
      unmapped_accounts: [],
    },
    {
      entity_id: "e2",
      entity_label: "Mfg Ltd",
      status: "unmapped",
      as_of: "2026-11-01T08:01:00Z",
      unmapped_accounts: ["Cash - MFG"],
    },
  ],
  totals: [
    {
      group_account_id: "a1",
      code: "1000",
      name: "Cash",
      currency_ref: "USD",
      debit: "5000.00",
      credit: "0",
    },
    {
      group_account_id: null,
      code: null,
      name: null,
      currency_ref: "KES",
      debit: "3000.00",
      credit: "3000.00",
    },
  ],
  eliminations: [
    {
      ic_recon_run_id: "g9",
      entity_id: "e1",
      counterparty_entity_id: "e2",
      currency_ref: "USD",
      amount: "1000.00",
    },
  ],
  open_ic_cases: 1,
}

function gcApi(api: FakeApi, entities = [HQ, MFG]) {
  return api
    .on("GET", "/workspace/:ws/group/entities", () => ({ data: entities }))
    .on("GET", "/workspace/:ws/group/accounts", () => ({ data: [CASH] }))
    .on("POST", "/workspace/:ws/group/accounts", () => ({ message: "ok" }))
    .on("GET", "/workspace/:ws/workflows/close-packs/:id", () => ({
      data: pack,
    }))
    .on("POST", "/workspace/:ws/workflows/close-packs", () => ({
      status: 202,
      body: { data: { close_pack_id: "p1" } },
    }))
    .on("GET", "/workspace/:ws/group/entities/:id/account-map", () => ({
      data: [{ account_ext_id: "Old - MFG", group_account_id: "a1" }],
    }))
    .on("POST", "/workspace/:ws/group/entities/:id/account-map", () => ({
      message: "ok",
    }))
}

test("prepares a pack and shows each entity, the totals per currency and the eliminations", async ({
  page,
  api,
}) => {
  gcApi(api)
  await page.goto("/finance/group-close")
  await expect(
    page.getByRole("heading", { name: "Group close", level: 1 })
  ).toBeVisible()
  await page.getByLabel("Period end").fill("2026-10-31")
  await page.getByRole("button", { name: "Prepare pack" }).click()
  await expect
    .poll(
      () => api.callsTo("POST", "/workspace/:ws/workflows/close-packs").length
    )
    .toBe(1)
  const call = api.callsTo("POST", "/workspace/:ws/workflows/close-packs")[0]!
  expect(call.body).toEqual({ period_end: "2026-10-31" })
  expect(call.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)
  await expect(page).toHaveURL(/\/finance\/group-close\?pack=p1$/)

  const pack = page.getByRole("region", { name: "Group pack" })
  await expect(
    pack.getByText(/Management pack; not audited consolidation/)
  ).toBeVisible()
  await expect(pack.getByTestId("entity-age").getByText("HQ Inc")).toBeVisible()
  await expect(
    pack.getByText("Not ready yet: 1 entities need a look.")
  ).toBeVisible()
  await expect(pack.getByText("Accounts to map")).toBeVisible()
  await expect(pack.getByRole("cell", { name: "1000 Cash" })).toBeVisible()
  await expect(pack.getByRole("cell", { name: "Not mapped yet" })).toBeVisible()
  await expect(pack.getByRole("cell", { name: "KES" })).toBeVisible()
  await expect(pack.getByText("1000.00 USD")).toBeVisible()
  await expect(
    pack.getByText("1 intercompany differences are still open for this period.")
  ).toBeVisible()
  await expect(
    pack.getByText("Checked against the documented ERP APIs.")
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  // map the unmapped account: today's map is kept, the new row is added
  await pack.getByLabel("Cash - MFG").selectOption("a1")
  await pack.getByRole("button", { name: "Save mapping" }).click()
  await expect(
    pack.getByText("Saved. Prepare the pack again to use it.")
  ).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/group/entities/:id/account-map")[0]!
      .body
  ).toEqual({
    maps: [
      { account_ext_id: "Old - MFG", group_account_id: "a1" },
      { account_ext_id: "Cash - MFG", group_account_id: "a1" },
    ],
  })
})

test("the group chart is edited and saved in full", async ({ page, api }) => {
  gcApi(api)
  await page.goto("/finance/group-close")
  await page.getByText("Group chart (1 accounts)").click()
  await page.getByRole("button", { name: "Add account" }).click()
  await page.getByLabel("Code").nth(1).fill("4000")
  await page.getByLabel("Name").nth(1).fill("Revenue")
  await page.getByLabel("Class").nth(1).selectOption("income")
  await page.getByRole("button", { name: "Save chart" }).click()
  await expect(page.getByText("Saved.", { exact: true })).toBeVisible()
  expect(api.callsTo("POST", "/workspace/:ws/group/accounts")[0]!.body).toEqual(
    {
      accounts: [
        { code: "1000", name: "Cash", class: "asset" },
        { code: "4000", name: "Revenue", class: "income" },
      ],
    }
  )
  await expectFits(page)
})

test("without active entities the screen points to setup", async ({
  page,
  api,
}) => {
  gcApi(api, [{ ...HQ, status: "paused" }])
  await page.goto("/finance/group-close")
  await expect(page.getByText("Add your group entities first")).toBeVisible()
  await expect(
    page.getByRole("link", { name: "Set up group entities" })
  ).toBeVisible()
  await expectFits(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/close-packs", status: 422 },
      ],
    },
  })

  test("a refused pack says why in words", async ({ page, api }) => {
    gcApi(api).on("POST", "/workspace/:ws/workflows/close-packs", () => ({
      status: 422,
      body: {
        message: "This entity is paused. Turn it on in group settings first.",
        code: "entity_not_active",
      },
    }))
    await page.goto("/finance/group-close")
    await page.getByRole("button", { name: "Prepare pack" }).click()
    await expect(
      page.getByText(
        "This entity is paused. Turn it on in group settings first."
      )
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})
