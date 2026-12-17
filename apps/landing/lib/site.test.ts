import { describe, expect, it } from "vitest"

import { appLinks, contactEmail } from "./site"

describe("contactEmail", () => {
  it("falls back to the placeholder address until one is configured", () => {
    expect(contactEmail(undefined)).toBe("hello@genesy.app")
  })

  it("uses the configured address, trimmed", () => {
    expect(contactEmail("  team@example.org ")).toBe("team@example.org")
  })
})

describe("appLinks", () => {
  it("points at the production hosts by default", () => {
    expect(appLinks({})).toEqual({
      flow: "https://flow.genesy.app",
      shop: "https://shop.genesy.app",
      office: "https://office.genesy.app",
      field: "https://app.ruahaenergy.com",
      till: "https://till.genesy.app",
    })
  })

  it("takes a host per app from the environment", () => {
    expect(
      appLinks({ NEXT_PUBLIC_SHOP_URL: "https://staging-shop.genesy.app" }).shop
    ).toBe("https://staging-shop.genesy.app")
  })
})
