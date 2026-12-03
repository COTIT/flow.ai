import { expectNoRawValues } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-19 access review across ERPs against the mocked API.
// Shapes from contracts.md §16.5 / §16.11 (Sample data).

const list = <T>(rows: T[]) => ({
  data: rows,
  meta: {
    ...meta1,
    from: rows.length ? 1 : null,
    to: rows.length || null,
    total: rows.length,
  },
})
const link = (id: string, entity: string, label: string, ext: string) => ({
  id,
  entity_id: entity,
  entity_label: label,
  ext_id: ext,
  match_basis: "email",
  status: "suggested",
  decided_by: null,
  decided_at: null,
})
const PETER = {
  id: "p2",
  kind: "person",
  label: "Peter Otieno",
  links: [
    link("l3", "e1", "Retail Ltd", "8"),
    link("l4", "e2", "Distribution Ltd", "peter@group.co.ke"),
  ],
}
const entities = [
  {
    id: "e1",
    connection_id: "c1",
    provider: "odoo",
    scope_ref: "1",
    legal_name: "Retail Ltd",
    functional_currency_ref: "KES",
    status: "active",
  },
  {
    id: "e2",
    connection_id: "c2",
    provider: "erpnext",
    scope_ref: "Dist",
    legal_name: "Distribution Ltd",
    functional_currency_ref: "KES",
    status: "active",
  },
]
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
const sources = [
  {
    entity_id: "e1",
    entity_label: "Retail Ltd",
    status: "succeeded",
    reason: null,
    as_of: "2026-12-03T03:00:00Z",
  },
  {
    entity_id: "e2",
    entity_label: "Distribution Ltd",
    status: "succeeded",
    reason: null,
    as_of: "2026-12-03T03:01:00Z",
  },
]
const run = {
  group_run_id: "g1",
  status: "succeeded",
  sources,
  ns_roles_label: null as string | null,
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

/** Query strings of the group parties searches (the people list). */
const partyQueries: string[] = []

function arApi(api: FakeApi, r = run) {
  partyQueries.length = 0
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
    .on("POST", "/workspace/:ws/group/access-rights", () => ({
      message: "ok",
    }))
    .on("GET", "/workspace/:ws/group/entities", () => ({ data: entities }))
    .on("GET", "/workspace/:ws/group/parties", ({ query }) => {
      partyQueries.push(query.toString())
      return list([PETER])
    })
    .on(
      "POST",
      "/workspace/:ws/group/parties/:party/links/:link/decide",
      () => ({
        data: {
          ...PETER,
          links: PETER.links.map((l) => ({ ...l, status: "confirmed" })),
        },
      })
    )
}

test("access review: data age, a conflict across two ERPs with its case, start a review", async ({
  page,
  api,
}) => {
  arApi(api)
  await page.goto("/integrations/access")
  await expect(
    page.getByRole("heading", { name: "Access review", level: 1 })
  ).toBeVisible()
  const result = page.getByRole("region", { name: "Review result" })
  await expect(result.getByTestId("entity-age")).toContainText("Retail Ltd")
  await expect(
    result.getByText(
      "1 people hold rights that must not go together. Each one has a review case."
    )
  ).toBeVisible()
  await expect(result.getByText(/Sayla changes nothing/)).toBeVisible()
  const lines = result.getByRole("list", {
    name: "People with conflicting rights",
  })
  await expect(lines).toContainText("Jane Achieng · Vendor and payment")
  await expect(lines).toContainText("Retail Ltd · group 12 · user 7")
  await expect(lines).toContainText(
    "Distribution Ltd · group Accounts Manager · user jane@group.co.ke"
  )
  await expect(lines.getByText("Review case open")).toBeVisible()
  await expect(
    result.getByText("2 user records to confirm below.", { exact: false })
  ).toBeVisible()
  await expect(result.getByText(/NetSuite roles/)).toHaveCount(0)
  await expectFits(page)
  await expectNoRawValues(page)

  await page.getByRole("button", { name: "Review access" }).click()
  const posts = () =>
    api.callsTo("POST", "/workspace/:ws/workflows/access-review/runs")
  await expect.poll(() => posts().length).toBe(1)
  expect(posts()[0]!.body).toEqual({})
  expect(posts()[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)
})

test("people to confirm: same e-mail domain and name, confirm and reject with a reason", async ({
  page,
  api,
}) => {
  arApi(api)
  await page.goto("/integrations/access")
  const people = page.getByRole("region", { name: "People to confirm" })
  await expect(people.getByText("Peter Otieno")).toBeVisible()
  expect(partyQueries[0]).toContain("kind=person")
  expect(partyQueries[0]).toContain("status=suggested")
  await expectFits(page)

  await people.getByRole("button", { name: "Same person" }).first().click()
  const decided = () =>
    api.callsTo(
      "POST",
      "/workspace/:ws/group/parties/:party/links/:link/decide"
    )
  await expect.poll(() => decided().length).toBe(1)
  expect(decided()[0]!.body).toEqual({ decision: "confirm", ext_id: "8" })

  await people.getByRole("button", { name: "Not the same" }).last().click()
  await people.getByPlaceholder("Why not the same?").fill("Two people")
  await people.getByRole("button", { name: "Save" }).click()
  await expect.poll(() => decided().length).toBe(2)
  expect(decided()[1]!.body).toEqual({
    decision: "reject",
    ext_id: "peter@group.co.ke",
    reason: "Two people",
  })
})

test("rights and rules: shown by label and saved as one full replace", async ({
  page,
  api,
}) => {
  arApi(api)
  await page.goto("/integrations/access")
  const form = page.getByRole("region", { name: "Rights and rules" })
  await expect(form.getByLabel("Right", { exact: true }).first()).toHaveValue(
    "Approves payment"
  )
  await expect(form.getByLabel("First right")).toHaveValue("Creates vendor")
  await expect(form.getByLabel("Second right")).toHaveValue("Approves payment")

  await form.getByRole("button", { name: "Add right" }).click()
  await form.getByLabel("Right", { exact: true }).last().fill("Posts journals")
  await form.getByRole("button", { name: "Add group" }).last().click()
  await form.getByLabel("Group or role id").last().fill("Accounts User")
  await form
    .getByLabel("Entity", { exact: true })
    .last()
    .selectOption("Distribution Ltd")
  await form.getByRole("button", { name: "Save rights" }).click()
  const saves = () => api.callsTo("POST", "/workspace/:ws/group/access-rights")
  await expect.poll(() => saves().length).toBe(1)
  expect(saves()[0]!.body).toEqual({
    rights: [
      {
        label: "Approves payment",
        grants: [{ entity_id: "e2", grant_ext_id: "Accounts Manager" }],
      },
      {
        label: "Creates vendor",
        grants: [{ entity_id: "e1", grant_ext_id: "12" }],
      },
      {
        label: "Posts journals",
        grants: [{ entity_id: "e2", grant_ext_id: "Accounts User" }],
      },
    ],
    rules: [
      {
        right_a: "Creates vendor",
        right_b: "Approves payment",
        label: "Vendor and payment",
      },
    ],
  })
  await expect(page.getByText("Rights saved.")).toBeVisible()
  await expectFits(page)
})

test("NetSuite roles are labelled; a clean review says so", async ({
  page,
  api,
}) => {
  arApi(api, {
    ...run,
    ns_roles_label: "documented contract only",
    suggested_links: 0,
    lines: [],
  }).on("GET", "/workspace/:ws/group/parties", () => list([]))
  await page.goto("/integrations/access")
  await expect(
    page.getByText(/NetSuite roles are read as the documentation describes/)
  ).toBeVisible()
  await expect(
    page.getByText("Nobody holds two rights that must not go together.")
  ).toBeVisible()
  await expect(page.getByText("Nothing to confirm.")).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test("a running review waits; no review yet shows how to start", async ({
  page,
  api,
}) => {
  arApi(api, { ...run, status: "running", lines: [] })
  await page.goto("/integrations/access")
  await expect(page.getByText(/Reading each ERP/)).toBeVisible()
  const btn = page.getByRole("button", { name: "Review access" })
  await expect(btn).toHaveAttribute("aria-busy", "true")

  arApi(api).on("GET", "/workspace/:ws/workflows/access-review/runs", () =>
    list([])
  )
  await page.reload()
  await expect(page.getByText("No review yet")).toBeVisible()
  await expectFits(page)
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
      () => ({
        status: 403,
        body: { message: "This action is unauthorized." },
      })
    )
    await page.goto("/integrations/access")
    await page.getByRole("button", { name: "Review access" }).click()
    await expect(
      page.getByText("You do not have access to this.")
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})
