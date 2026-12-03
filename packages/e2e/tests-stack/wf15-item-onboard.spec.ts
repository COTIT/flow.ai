import { execFileSync } from "node:child_process"
import type { APIRequestContext } from "@playwright/test"

import {
  allowLater,
  apiAs,
  container,
  cred,
  expect,
  loginOffice,
  test,
  unique,
  urls,
} from "../src/stack"
import { freshWorkspace } from "../src/accounting"
import { expectNoRawValues } from "../src/test"

// WF-15 new item onboarding against the real API and worker (INTEGRATIONS_PROVIDERS=fake). The
// Sayla Office entity is the in-process provider, so the whole path runs: dry-run read, submit,
// another person's approval, one execution, the product created once in Office. ERP targets wait
// for gate W2-L10 and are covered by the API engine tests against documented-contract fakes.

const outsider = () => cred("office (AFM)", "owner")

/** One statement in this stack's Postgres; first line of output. */
function sql(statement: string) {
  return execFileSync(
    "docker",
    [
      "exec",
      container,
      "psql",
      "-U",
      "postgres",
      "-d",
      "genesy",
      "-qAtc",
      statement,
    ],
    { encoding: "utf8" }
  )
    .trim()
    .split("\n")[0]!
}

async function status(
  request: APIRequestContext,
  token: string,
  method: "GET" | "POST",
  path: string,
  data?: unknown
) {
  const r = await request.fetch(`${urls.api}/v1${path}`, {
    method,
    headers: { Authorization: `Bearer ${token}` },
    data,
  })
  return r.status()
}

// The deliberate refusal hits a URL with ids made at run time: allowed, exactly, just before it.
const late = allowLater()
test.use({
  // eslint-disable-next-line no-empty-pattern -- Playwright reads fixture deps from the pattern
  allow: async ({}, use) => use(late.allow),
})

test("propose a new item, another person approves, Sayla creates it once in Office", async ({
  page,
  request,
}) => {
  const { login, api } = await freshWorkspace(request, "wf15")
  const tag = unique()
  const office = await api.post<{ connection_id: string }>(
    api.ws("/integrations/connections"),
    {
      provider: "office",
      label: `Office ${tag}`,
      config: {},
    }
  )
  await api.post(
    api.ws(`/integrations/connections/${office.connection_id}/test`),
    {}
  )
  await api.post(api.ws("/group/entities"), {
    entities: [
      {
        connection_id: office.connection_id,
        scope_ref: "office",
        legal_name: `Shop ${tag}`,
        functional_currency_ref: "KES",
      },
    ],
  })
  const [entity] = await api.get<{ id: string }[]>(api.ws("/group/entities"))
  const code = `MF-${tag}`.slice(0, 40)

  await loginOffice(page, login)
  await page.goto(`${urls.office}/integrations/items`)
  await expect(
    page.getByRole("heading", { name: "New items", level: 1 })
  ).toBeVisible()
  const form = page.getByRole("form", { name: "New item" })
  await form.getByLabel("Item name").fill(`Maize flour ${tag}`)
  await form.getByLabel("Item code").fill(code)
  await form.getByText(`Shop ${tag} · Sayla Office`).click()
  await form.getByRole("button", { name: "Check and save draft" }).click()
  await expect(page.getByText(/Draft saved/)).toBeVisible()
  const card = page.getByTestId("item-proposal").first()
  await expect(card.getByText("Ready")).toBeVisible()

  // Nobody else can approve yet: the refusal reads as a sentence.
  const [draft] = await api.get<{ id: string }[]>(
    api.ws("/workflows/item-onboarding")
  )
  late.add(
    `${urls.office}/v1${api.ws(`/workflows/item-onboarding/${draft!.id}/submit`)}`,
    422
  )
  await card.getByRole("button", { name: "Send for approval" }).click()
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Send for approval" })
    .click()
  await expect(
    page.getByText(/Nobody else in this workspace can approve this/)
  ).toBeVisible()
  await expectNoRawValues(page)

  // A second member with approval rights (this test's own rows).
  const bea = await freshWorkspace(request, "wf15b")
  const beaId = (await bea.api.get<{ user: { id: string } }>("/me")).user.id
  const ws = api.ws("").split("/")[2]!
  sql(
    `WITH m AS (INSERT INTO workspace_members (workspace_id, user_id) VALUES ('${ws}', '${beaId}')),
          t AS (INSERT INTO teams (workspace_id, name, description) VALUES ('${ws}', 'Approvers ${tag}', 'e2e') RETURNING id),
          p AS (INSERT INTO team_permissions (team_id, permission) SELECT id, unnest(ARRAY['integration.approve', 'product.create']) FROM t)
     INSERT INTO team_members (team_id, user_id) SELECT id, '${beaId}' FROM t`
  )
  await card.getByRole("button", { name: "Send for approval" }).click()
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Send for approval" })
    .click()
  await expect(page.getByText("Sent for approval.")).toBeVisible()
  await expect(card.getByText("Waiting for approval")).toBeVisible()

  // The requester cannot approve; Bea can.
  const [proposal] = await api.get<
    { id: string; approval_request_id: string }[]
  >(api.ws("/workflows/item-onboarding"))
  const req = proposal!.approval_request_id
  const fp = sql(
    `SELECT fingerprint FROM approval_requests WHERE id = '${req}'`
  )
  expect(
    await status(
      request,
      api.token,
      "POST",
      api.ws(`/approvals/requests/${req}/approve`),
      {
        fingerprint: fp,
      }
    )
  ).toBe(403)
  const r = await request.post(
    `${urls.api}/v1${api.ws(`/approvals/requests/${req}/approve`)}`,
    {
      headers: { Authorization: `Bearer ${bea.api.token}` },
      data: { fingerprint: fp },
    }
  )
  expect(r.status()).toBe(200)

  // The worker creates the product once; the target reads Created.
  await expect(async () => {
    await page.reload()
    await expect(
      page.getByTestId("item-proposal").first().getByText("Done")
    ).toBeVisible()
  }).toPass({ timeout: 30_000 })
  await expect(
    page.getByTestId("item-target").first().getByText("Created")
  ).toBeVisible()
  expect(
    sql(
      `SELECT count(*) FROM products WHERE workspace_id = '${ws}' AND reference = '${code}'`
    )
  ).toBe("1")
  await expectNoRawValues(page)

  // Another workspace never sees the proposal, its template or the entity.
  const other = await apiAs(request, outsider())
  expect(
    await status(
      request,
      other.token,
      "GET",
      other.ws(`/workflows/item-onboarding/${proposal!.id}`)
    )
  ).toBe(404)
  expect(
    await status(
      request,
      other.token,
      "GET",
      other.ws(`/group/entities/${entity!.id}/item-template`)
    )
  ).toBe(404)
  expect(
    await status(
      request,
      other.token,
      "POST",
      other.ws("/workflows/item-onboarding"),
      {
        label: "x",
        fields: { code: "X1" },
        target_entity_ids: [entity!.id],
      }
    )
  ).toBe(404)
})
