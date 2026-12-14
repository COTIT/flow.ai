import { choose, expect, expectFits, paged, test, type FakeApi } from "./fake-api"

const usd = { id: "cur-usd", asset_type: "USD", decimals: 2, name: "US dollar" }

function tillApi(api: FakeApi) {
  const registers = [
    {
      id: "reg-1",
      name: "Shop till 1",
      warehouse_id: "wh-shop",
      currency_id: usd.id,
      key_prefix: "gtk_ab12",
      paired_at: null as string | null,
      created_at: "2026-10-01T08:00:00Z",
    },
  ]
  let codes = 0
  const users = [
    {
      id: "tu-1",
      name: "Amina",
      user_id: null as string | null,
      active: true,
      locked: true,
      created_at: "2026-10-01T08:00:00Z",
    },
  ]
  const salesQueries: string[] = []
  api
    .on("GET", "/workspace/:ws/currencies", () => paged([usd]))
    .on("GET", "/workspace/:ws/warehouses", () =>
      paged([{ id: "wh-shop", name: "Iringa shop" }])
    )
    .on("GET", "/workspace/:ws/till/registers", () => paged(registers))
    .on("POST", "/workspace/:ws/till/registers", ({ body }) => {
      const reg = {
        ...registers[0]!,
        ...(body as object),
        id: "reg-2",
        key_prefix: "gtk_cd34",
      }
      registers.push(reg)
      return {
        status: 201,
        body: { data: { ...reg, key: "gtk_cd34_DEVICE_SECRET" } },
      }
    })
    .on("POST", "/workspace/:ws/till/registers/:id/pairing", () => {
      codes += 1
      return {
        status: 201,
        body: {
          data: {
            code: codes === 1 ? "K7Q4-MZPX" : "R2D2-C3P0",
            workspace: "afm",
            expires_at: "2026-11-02T10:10:00Z",
          },
        },
      }
    })
    .on("POST", "/workspace/:ws/till/registers/:id/key", ({ params }) => {
      registers.find((r) => r.id === params[1])!.key_prefix = "gtk_ef56"
      return { data: { key: "gtk_ef56_NEW_SECRET" } }
    })
    .on("GET", "/workspace/:ws/users", () =>
      paged([
        { id: "m1", name: "Amina", email: "amina@example.com", active: true },
        { id: "m2", name: "Former member", email: "former@example.com", active: false },
      ])
    )
    .on("GET", "/workspace/:ws/till/users", () => ({ data: users }))
    .on("POST", "/workspace/:ws/till/users", ({ body }) => {
      const b = body as { name: string }
      users.push({ ...users[0]!, id: "tu-2", name: b.name, locked: false })
      return { status: 201, body: { data: users.at(-1) } }
    })
    .on("PATCH", "/workspace/:ws/till/users/:id", ({ params, body }) => {
      const u = users.find((x) => x.id === params[1])!
      const b = body as { active?: boolean; pin?: string; user_id?: string | null }
      if (b.user_id !== undefined) u.user_id = b.user_id
      if (b.pin) u.locked = false
      if (b.active !== undefined) u.active = b.active
      return { data: u }
    })
    .on("GET", "/workspace/:ws/till/vaults", () => ({
      data: [
        {
          id: "v-1",
          name: "Office safe",
          currency_id: usd.id,
          balance: 125000,
          created_at: "2026-10-01T08:00:00Z",
        },
      ],
    }))
    .on("POST", "/workspace/:ws/till/vaults", () => ({
      status: 201,
      body: { data: {} },
    }))
    .on("GET", "/workspace/:ws/till/shifts", () =>
      paged([
        {
          id: "sh-1",
          register_id: "reg-1",
          opened_by: "tu-1",
          opened_at: "2026-10-31T07:00:00Z",
          opening: 5000,
          expected: 15000,
          closed_by: "tu-1",
          closed_at: "2026-10-31T17:00:00Z",
          counted: 14500,
          difference: -500,
        },
        {
          id: "sh-2",
          register_id: "reg-1",
          opened_by: "tu-1",
          opened_at: "2026-11-01T07:00:00Z",
          opening: 5000,
          expected: 6200,
          closed_by: null,
          closed_at: null,
          counted: null,
          difference: null,
        },
      ])
    )
    .on("GET", "/workspace/:ws/till/sales", ({ query }) => {
      salesQueries.push(query.toString())
      const sale = {
        order_id: "ord-7",
        number: "POS-0007",
        client_ref: "c-7",
        register_id: "reg-1",
        till_user_id: "tu-1",
        method: "cash",
        total: 2400,
        server_total: 2500,
        price_mismatch: -100,
        mismatched_lines: 1,
        unsellable_lines: 0,
        due: 2400,
        rounding: 0,
        tendered: 3000,
        change: 600,
        card_reference: null,
        sold_at: "2026-11-01T09:00:00Z",
      }
      return paged(
        query.get("mismatch") === "true"
          ? [sale]
          : [
              sale,
              {
                ...sale,
                order_id: "ord-8",
                number: "POS-0008",
                price_mismatch: 0,
                mismatched_lines: 0,
                server_total: 2400,
              },
              {
                ...sale,
                order_id: "ord-9",
                number: "POS-0009",
                price_mismatch: 0,
                mismatched_lines: 0,
                unsellable_lines: 1,
                server_total: 2400,
              },
            ]
      )
    })
  return { salesQueries }
}

test("register: create leads to a pairing code; no device key is ever shown", async ({
  page,
  api,
}) => {
  tillApi(api)
  await page.goto("/till")
  await expect(page).toHaveURL(/\/till\/registers$/)
  await expect(page.getByRole("cell", { name: "Iringa shop" })).toBeVisible()
  await expect(page.getByText("Not paired")).toBeVisible()

  await page.getByRole("button", { name: "New register" }).click()
  const dialog = page.getByRole("dialog")
  await dialog.getByLabel("Name").fill("Shop till 2")
  await dialog.getByRole("button", { name: "Save" }).click()
  await expect(dialog.getByLabel("Pairing code")).toHaveText("K7Q4-MZPX")
  await expect(dialog.getByText("afm")).toBeVisible()
  expect(api.callsTo("POST", "/workspace/:ws/till/registers")[0]?.body).toEqual(
    {
      name: "Shop till 2",
      warehouse_id: "wh-shop",
      currency_id: null,
    }
  )
  await expect(page.getByText(/gtk_/)).toHaveCount(0)

  await dialog.getByRole("button", { name: "New code" }).click()
  await expect(dialog.getByLabel("Pairing code")).toHaveText("R2D2-C3P0")
  await page.keyboard.press("Escape")
  await expect(page.getByText("R2D2-C3P0")).toHaveCount(0)
})

test("register: pair a till, and disconnect asks first and shows no key", async ({
  page,
  api,
}) => {
  tillApi(api)
  await page.goto("/till/registers")
  const row = page.getByRole("row", { name: /Shop till 1/ })
  await row.getByRole("button", { name: "Pair a till" }).click()
  await expect(
    page.getByRole("dialog").getByLabel("Pairing code")
  ).toHaveText("K7Q4-MZPX")
  expect(
    api.callsTo("POST", "/workspace/:ws/till/registers/:id/pairing")
  ).toHaveLength(1)
  await page.keyboard.press("Escape")

  await row.getByRole("button", { name: "Disconnect till" }).click()
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Cancel" })
    .click()
  await expect(page.getByRole("alertdialog")).toBeHidden()
  expect(
    api.callsTo("POST", "/workspace/:ws/till/registers/:id/key")
  ).toHaveLength(0)

  await row.getByRole("button", { name: "Disconnect till" }).click()
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Disconnect till" })
    .click()
  await expect(
    page.getByRole("status").filter({
      hasText: "The till on Shop till 1 is disconnected.",
    })
  ).toBeVisible()
  await expect(page.getByText(/gtk_/)).toHaveCount(0)
})

test.describe("pairing without rights", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/till/registers/reg-1/pairing", status: 403 },
      ],
    },
  })

  test("shows the error and no code", async ({ page, api }) => {
    tillApi(api)
    api.on("POST", "/workspace/:ws/till/registers/:id/pairing", () => ({
      status: 403,
      body: { message: "This action is unauthorized." },
    }))
    await page.goto("/till/registers")
    await page
      .getByRole("row", { name: /Shop till 1/ })
      .getByRole("button", { name: "Pair a till" })
      .click()
    await expect(
      page.getByRole("dialog").getByRole("alert")
    ).toContainText("This action is unauthorized.")
    await expect(page.getByLabel("Pairing code")).toHaveCount(0)
  })
})

test("till users can link and unlink active Office members without resetting the PIN", async ({ page, api }) => {
  tillApi(api)
  await page.goto("/till/users")
  const action = page.getByRole("button", { name: "Office access for Amina" })
  const member = page.getByRole("combobox", { name: "Office member" })
  const save = page.getByRole("dialog").getByRole("button", { name: "Save" })
  await action.click()
  await expect(member.getByRole("option", { name: /Former member/ })).toHaveCount(0)
  await member.selectOption({ label: "Amina · amina@example.com" })
  await save.click()
  await expect(page.getByText("Linked to Office")).toBeVisible()
  await expect(page.getByText("Locked")).toBeVisible()
  await action.click()
  await expect(member).toHaveValue("m1")
  await member.selectOption({ label: "PIN only" })
  await save.click()
  await expect(page.getByText("Linked to Office")).toHaveCount(0)
  expect(api.callsTo("PATCH", "/workspace/:ws/till/users/:id").map((c) => c.body)).toEqual([
    { user_id: "m1" }, { user_id: null },
  ])
  await expectFits(page)
})

test("till users: add, reset PIN, deactivate (cancel sends nothing)", async ({
  page,
  api,
}) => {
  tillApi(api)
  await page.goto("/till/users")
  await expect(page.getByText("Locked")).toBeVisible()

  await page.getByRole("button", { name: "New till user" }).click()
  await page.getByRole("dialog").getByLabel("Name").fill("Baraka")
  await page.getByRole("dialog").getByLabel("PIN (4 to 8 digits)").fill("4821")
  await page.getByRole("dialog").getByRole("button", { name: "Save" }).click()
  await expect(
    page.getByRole("cell", { name: "Baraka", exact: true })
  ).toBeVisible()
  await expect(
    page.getByRole("status").filter({ hasText: "Till user added." })
  ).toBeVisible()
  expect(api.callsTo("POST", "/workspace/:ws/till/users")[0]?.body).toEqual({
    name: "Baraka",
    pin: "4821",
  })

  await page.getByRole("button", { name: "New PIN for Amina" }).click()
  await page.getByRole("dialog").getByRole("button", { name: "Cancel" }).click()
  await expect(page.getByRole("dialog")).toBeHidden()
  expect(api.callsTo("PATCH", "/workspace/:ws/till/users/:id")).toHaveLength(0)
  await page.getByRole("button", { name: "New PIN for Amina" }).click()
  await page.getByRole("dialog").getByLabel("PIN (4 to 8 digits)").fill("1357")
  await page.getByRole("dialog").getByRole("button", { name: "Save" }).click()
  await expect(page.getByText("Locked")).toHaveCount(0)
  expect(
    api.callsTo("PATCH", "/workspace/:ws/till/users/:id")[0]?.body
  ).toEqual({ pin: "1357" })

  const amina = page.getByRole("row", { name: /Amina/ })
  await amina.getByRole("button", { name: "Deactivate" }).click()
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Cancel" })
    .click()
  await expect(page.getByRole("alertdialog")).toBeHidden()
  expect(api.callsTo("PATCH", "/workspace/:ws/till/users/:id")).toHaveLength(1)
  await amina.getByRole("button", { name: "Deactivate" }).click()
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Deactivate" })
    .click()
  await expect(amina.getByText("Inactive")).toBeVisible()
  expect(
    api.callsTo("PATCH", "/workspace/:ws/till/users/:id")[1]?.body
  ).toEqual({ active: false })
})

test("vault balances and shift differences in the register's currency", async ({
  page,
  api,
}) => {
  tillApi(api)
  await page.goto("/till/vaults")
  await expect(page.getByRole("cell", { name: "$1,250.00" })).toBeVisible()
  await page.getByRole("link", { name: "Shifts" }).click()
  await expect(page.getByRole("cell", { name: "-$5.00" })).toBeVisible()
  // Short or over is gold; the API's own difference decides it.
  await expect(
    page.getByRole("cell", { name: "-$5.00" }).locator("[data-slot=badge]")
  ).toHaveAttribute("data-variant", "gold")
  await expect(page.getByRole("cell", { name: "$145.00" })).toBeVisible()
  await expect(page.getByText("Open", { exact: true })).toBeVisible()
})

test("till sales: the mismatch filter goes to the API", async ({
  page,
  api,
}) => {
  const { salesQueries } = tillApi(api)
  await page.goto("/till/sales")
  await expect(page.getByRole("link", { name: "POS-0008" })).toBeVisible()
  const only = page.getByRole("switch", {
    name: "Only sales with other prices than the catalog",
  })
  await expect(only).not.toBeChecked()
  await only.click()
  await expect(page).toHaveURL(/mismatch=true/)
  await expect(page.getByRole("link", { name: "POS-0008" })).toHaveCount(0)
  await expect(
    page.getByRole("cell", { name: "-$1.00 (1 lines)" })
  ).toBeVisible()
  expect(salesQueries.at(-1)).toBe("mismatch=true")
  await expect(only).toBeChecked()
  await expect(page.getByRole("link", { name: "POS-0007" })).toHaveAttribute(
    "href",
    "/orders/ord-7"
  )
})

/** Two registers, so the register filter has a choice. */
function twoRegisters(api: FakeApi) {
  api.on("GET", "/workspace/:ws/till/registers", () =>
    paged(
      ["Shop till 1", "Market stall"].map((name, i) => ({
        id: `reg-${i + 1}`,
        name,
        warehouse_id: "wh-shop",
        currency_id: usd.id,
        key_prefix: null,
        paired_at: null,
        created_at: "2026-10-01T08:00:00Z",
      }))
    )
  )
}

test("till shifts: only open and per register, kept in the address", async ({
  page,
  api,
}) => {
  tillApi(api)
  twoRegisters(api)
  const asked: string[] = []
  api.on("GET", "/workspace/:ws/till/shifts", ({ query }) => {
    asked.push(query.toString())
    return paged([])
  })
  await page.goto("/till/shifts")
  const only = page.getByRole("switch", { name: "Only open" })
  await expect(only).not.toBeChecked()
  await only.click()
  await expect(page).toHaveURL(/open=true/)
  await expect(only).toBeChecked()
  await expect.poll(() => asked.at(-1)).toBe("open=true")

  await choose(page, "Register", "Market stall")
  await expect(page).toHaveURL(/register_id=reg-2/)
  await expect.poll(() => asked.at(-1)).toBe("open=true&register_id=reg-2")

  // The overview's "Shifts" link lands on the open ones.
  await page.goto("/till/shifts?open=true")
  await expect(page.getByRole("switch", { name: "Only open" })).toBeChecked()
  await expectFits(page)
})

test("till sales: per register, next to the mismatch switch", async ({ page, api }) => {
  const { salesQueries } = tillApi(api)
  twoRegisters(api)
  await page.goto("/till/sales?mismatch=true")
  await choose(page, "Register", "Market stall")
  await expect(page).toHaveURL(/mismatch=true&register_id=reg-2/)
  await expect.poll(() => salesQueries.at(-1)).toBe("mismatch=true&register_id=reg-2")
  await choose(page, "Register", "All registers")
  await expect(page).toHaveURL(/\/till\/sales\?mismatch=true$/)
  await expectFits(page)
})

test("vault: create in a picked currency or the main one; the list shows it", async ({
  page,
  api,
}) => {
  tillApi(api)
  const vaults: Record<string, unknown>[] = []
  api
    .on("GET", "/workspace/:ws/till/vaults", () => ({ data: vaults }))
    .on("POST", "/workspace/:ws/till/vaults", ({ body }) => {
      const v = { id: `v-${vaults.length + 1}`, balance: 0, ...(body as object) }
      vaults.push(v)
      return { status: 201, body: { data: v } }
    })
  await page.goto("/till/vaults")
  await expect(page.getByText("No vaults yet.")).toBeVisible()

  await page.getByRole("button", { name: "New vault" }).click()
  const dialog = page.getByRole("dialog")
  await dialog.getByLabel("Name").fill("Market float")
  await dialog.getByLabel("Currency").selectOption({ label: "USD" })
  await dialog.getByRole("button", { name: "Save" }).click()
  await expect(dialog).toBeHidden()
  await expect(
    page.getByRole("status").filter({ hasText: "Vault added." })
  ).toBeVisible()
  await expect(page.getByRole("cell", { name: "Market float" })).toBeVisible()
  await expect(page.getByRole("cell", { name: "$0.00" })).toBeVisible()

  await page.getByRole("button", { name: "New vault" }).click()
  await dialog.getByLabel("Name").fill("Office safe")
  await dialog.getByRole("button", { name: "Save" }).click()
  await expect(page.getByRole("cell", { name: "Office safe" })).toBeVisible()
  expect(api.callsTo("POST", "/workspace/:ws/till/vaults").map((c) => c.body)).toEqual([
    { name: "Market float", currency_id: "cur-usd" },
    { name: "Office safe", currency_id: null },
  ])
  await expectFits(page)
})

// Each till admin form, filled the way a person would, and the API call it makes.
const tillForms = [
  {
    form: "new register",
    route: "/till/registers",
    path: "/workspace/:ws/till/registers",
    url: "/v1/workspace/w1/till/registers",
    open: "New register",
    fill: { Name: "Shop till 2" },
    field: "name",
  },
  {
    form: "new till user",
    route: "/till/users",
    path: "/workspace/:ws/till/users",
    url: "/v1/workspace/w1/till/users",
    open: "New till user",
    fill: { Name: "Baraka", "PIN (4 to 8 digits)": "12" },
    field: "pin",
  },
  {
    form: "new vault",
    route: "/till/vaults",
    path: "/workspace/:ws/till/vaults",
    url: "/v1/workspace/w1/till/vaults",
    open: "New vault",
    fill: { Name: "Market float" },
    field: "name",
  },
]
const labelOf: Record<string, string> = { name: "Name", pin: "PIN (4 to 8 digits)" }

for (const f of tillForms) {
  test.describe(() => {
    test.use({ allow: { responses: [{ url: f.url, status: 422 }] } })

    test(`${f.route} ${f.form}: the API's 422 shows at the ${f.field} field; the dialog keeps what was typed`, async ({
      page,
      api,
    }) => {
      tillApi(api)
      const message = `The ${f.field} is not valid.`
      api.on("POST", f.path, () => ({
        status: 422,
        body: {
          message: "The given data was invalid.",
          errors: { [f.field]: [message] },
        },
      }))
      await page.goto(f.route)
      await page.getByRole("button", { name: f.open }).click()
      const dialog = page.getByRole("dialog")
      for (const [label, value] of Object.entries(f.fill))
        await dialog.getByLabel(label).fill(value)
      await dialog.getByRole("button", { name: "Save" }).click()
      await expect(dialog.getByText(message), `${f.route} ${f.form} 422`).toBeVisible()
      const input = dialog.getByLabel(labelOf[f.field]!)
      await expect(input).toHaveAttribute("aria-invalid", "true")
      await expect(dialog.getByLabel("Name")).toHaveValue(f.fill.Name)
      expect(api.callsTo("POST", f.path)).toHaveLength(1)
      await expectFits(page)
    })
  })

  for (const { status, message } of [
    { status: 403, message: "This action is unauthorized." },
    { status: 409, message: "That name is already taken." },
  ])
    test.describe(() => {
      test.use({ allow: { responses: [{ url: f.url, status }] } })

      test(`${f.route} ${f.form}: the API's ${status} shows in the dialog; nothing is added`, async ({
        page,
        api,
      }) => {
        tillApi(api)
        api.on("POST", f.path, () => ({ status, body: { message } }))
        await page.goto(f.route)
        await page.getByRole("button", { name: f.open }).click()
        const dialog = page.getByRole("dialog")
        for (const [label, value] of Object.entries(f.fill))
          await dialog.getByLabel(label).fill(value === "12" ? "4821" : value)
        await dialog.getByRole("button", { name: "Save" }).click()
        await expect(
          dialog.getByRole("alert").filter({ hasText: message }),
          `${f.route} ${f.form} ${status}`
        ).toBeVisible()
        await expect(page.getByRole("status").filter({ hasText: /added/ })).toHaveCount(0)
        await expect(dialog.getByLabel("Pairing code")).toHaveCount(0)
        expect(api.callsTo("POST", f.path)).toHaveLength(1)
      })
    })
}

test.describe(() => {
  test.use({
    allow: { responses: [{ url: "/v1/workspace/w1/till/users/tu-1", status: 422 }] },
  })

  test("/till/users reset PIN: the API's 422 shows at the PIN; the user stays locked", async ({
    page,
    api,
  }) => {
    tillApi(api)
    api.on("PATCH", "/workspace/:ws/till/users/:id", () => ({
      status: 422,
      body: {
        message: "The given data was invalid.",
        errors: { pin: ["The PIN must be 4 to 8 digits."] },
      },
    }))
    await page.goto("/till/users")
    await page.getByRole("button", { name: "New PIN for Amina" }).click()
    const dialog = page.getByRole("dialog")
    await dialog.getByLabel("PIN (4 to 8 digits)").fill("99")
    await dialog.getByRole("button", { name: "Save" }).click()
    await expect(dialog.getByText("The PIN must be 4 to 8 digits.")).toBeVisible()
    await page.keyboard.press("Escape")
    await expect(page.getByText("Locked")).toBeVisible()
  })
})

test("till sales: a late offline sale with a product taken off sale says so in words", async ({
  page,
  api,
}) => {
  tillApi(api)
  await page.goto("/till/sales")
  const row = page.getByRole("row").filter({ hasText: "POS-0009" })
  await expect(row.getByText("1 line no longer for sale")).toBeVisible()
  await expect(
    page.getByRole("row").filter({ hasText: "POS-0008" }).getByText(/no longer for sale/)
  ).toHaveCount(0)
})
