import { expect, it } from "vitest"
import { readFileSync } from "node:fs"
import { partner } from "../scripts/partner.mjs"

it("publishes only the reviewed partner operations from the current API contract", () => {
  const download = readFileSync(
    new URL("../public/sayla-storefront.json", import.meta.url),
    "utf8"
  )
  expect(download).toBe(partner())
  expect(Object.keys(JSON.parse(download).paths)).toHaveLength(9)
})
