import { expectNoRawValues } from "../../src/test"
import type { FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import {
  expectFits,
  expectHubLink,
  link,
  list,
  needsYou,
  sources,
} from "./wf-c"

// WF-19 access review in Flow: the shared screen in the Flow frame, with one line on what needs
// the person now (Sample data, contracts.md §16.5 / §16.11).

const PETER = {
  id: "p2",
  kind: "person",
  label: "Peter Otieno",
  links: [
    link("l3", "e1", "Retail Ltd", "8", "email"),
    link("l4", "e2", "Distribution Ltd", "peter@group.co.ke", "email"),
  ],
}
const entity = (id: string, provider: string, name: string) => ({
  id,
  connection_id: `c-${id}`,
  provider,
  scope_ref: "1",
  legal_name: name,
  functional_currency_ref: "KES",
  status: "active",
})
const rights = {
  rights: [
    {
      id: "r2",
      label: "Approves payment",
      grants: [{ entity_id: "e2", grant_ext_id: "Accounts Manager" }],
    },
    {
      id: "r1",
      label: "Creates vendor",
      grants: [{ entity_id: "e1", grant_ext_id: "12" }],
    },
  ],
  rules: [
    {
      id: "u1",
      right_a_id: "r1",
      right_b_id: "r2",
      label: "Vendor and payment",
    },
  ],
}
const run = {
  group_run_id: "g1",
  status: "succeeded",
  sources,
  ns_roles_label: null,
  suggested_links: 2,
  lines: [
    {
      person_party_id: "p1",
      person_label: "Jane Achieng",
      rule_id: "u1",
      rule_label: "Vendor and payment",
      grants: [
        { entity_id: "e1", grant_ext_id: "12", user_ext_id: "7" },
        {
          entity_id: "e2",
          grant_ext_id: "Accounts Manager",
          user_ext_id: "jane@group.co.ke",
        },
      ],
      case_id: "c1",
    },
  ],
}
const summary = {
  group_run_id: "g1",
  status: "succeeded",
  conflicts: 1,
  created_at: "2026-12-03T03:00:00Z",
}

function arApi(api: FakeApi, r: object = run, people = [PETER]) {
  return api
    .on("GET", "/workspace/:ws/workflows/access-review/runs", () =>
      list([summary])
    )
    .on("GET", "/workspace/:ws/workflows/access-review/runs/:id", () => ({
      data: r,
    }))
    .on("POST", "/workspace/:ws/workflows/access-review/runs", () => ({
      status: 202,
      body: { data: { group_run_id: "g1" } },
    }))
    .on("GET", "/workspace/:ws/group/access-rights", () => ({ data: rights }))
    .on("GET", "/workspace/:ws/group/entities", () => ({
      data: [
        entity("e1", "odoo", "Retail Ltd"),
        entity("e2", "erpnext", "Distribution Ltd"),
      ],
    }))
    .on("GET", "/workspace/:ws/group/parties", () => list(people))
    .on(
      "POST",
      "/workspace/:ws/group/parties/:party/links/:link/decide",
      () => ({ data: PETER })
    )
}

test("access review in Flow: what needs you, the conflict, confirm a person", async ({
  page,
  api,
}) => {
  arApi(api)
  await page.goto("/integrations/access")
  await expect(
    page.getByRole("heading", { name: "Access review", level: 1 })
  ).toBeVisible()
  await expectHubLink(page)
  await expect(needsYou(page)).toHaveText(
    "Needs you now: 2 people to confirm · 1 person with conflicting rights"
  )
  const lines = page.getByRole("list", {
    name: "People with conflicting rights",
  })
  await expect(lines).toContainText("Jane Achieng · Vendor and payment")
  await expectFits(page)
  await expectNoRawValues(page)

  const people = page.getByRole("region", { name: "People to confirm" })
  await people.getByRole("button", { name: "Same person" }).first().click()
  const decided = () =>
    api.callsTo(
      "POST",
      "/workspace/:ws/group/parties/:party/links/:link/decide"
    )
  await expect.poll(() => decided().length).toBe(1)
  expect(decided()[0]!.body).toEqual({ decision: "confirm", ext_id: "8" })
})

test("a clean review says nothing needs you; no review yet shows how to start", async ({
  page,
  api,
}) => {
  arApi(api, { ...run, suggested_links: 0, lines: [] }, [])
  await page.goto("/integrations/access")
  await expect(needsYou(page)).toHaveText("Nothing needs you now.")
  await expect(
    page.getByText("Nobody holds two rights that must not go together.")
  ).toBeVisible()
  await expectFits(page)

  arApi(api).on("GET", "/workspace/:ws/workflows/access-review/runs", () =>
    list([])
  )
  await page.reload()
  await expect(page.getByText("No review yet")).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test("a review that is done before the first poll still refreshes the people list", async ({
  page,
  api,
}) => {
  let started = false
  arApi(api)
    .on("GET", "/workspace/:ws/group/parties", () =>
      list(started ? [PETER] : [])
    )
    .on("POST", "/workspace/:ws/workflows/access-review/runs", () => {
      started = true
      return { status: 202, body: { data: { group_run_id: "g2" } } }
    })
  await page.goto("/integrations/access")
  const people = page.getByRole("region", { name: "People to confirm" })
  await expect(people.getByText("Nothing to confirm.")).toBeVisible()
  await page.getByRole("button", { name: "Review access" }).click()
  await expect(people.getByText("Peter Otieno")).toBeVisible()
  await expect(needsYou(page)).toContainText("2 people to confirm")
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/access-review/runs", status: 403 },
      ],
    },
  })

  test("a refused review says why in words", async ({ page, api }) => {
    arApi(api).on(
      "POST",
      "/workspace/:ws/workflows/access-review/runs",
      () => ({ status: 403, body: { message: "This action is unauthorized." } })
    )
    await page.goto("/integrations/access")
    await page.getByRole("button", { name: "Review access" }).click()
    await expect(
      page.getByText("You do not have access to this.")
    ).toBeVisible()
    await expectFits(page)
    await expectNoRawValues(page)
  })
})
