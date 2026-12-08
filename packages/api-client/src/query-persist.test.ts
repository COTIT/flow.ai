import { describe, expect, it } from "vitest"

import { shouldPersist } from "./query-persist"

const q = (key: unknown[], status = "success") =>
  ({ queryKey: key, state: { status } }) as Parameters<typeof shouldPersist>[0]

describe("shouldPersist", () => {
  it("keeps a loaded workspace list and detail", () => {
    expect(shouldPersist(q(["/workspace/w1/products", { page: 1 }]))).toBe(true)
    expect(shouldPersist(q(["/workspace/w1/orders/o1"]))).toBe(true)
  })

  it("skips failed or loading queries", () => {
    expect(shouldPersist(q(["/workspace/w1/products"], "error"))).toBe(false)
    expect(shouldPersist(q(["/workspace/w1/products"], "pending"))).toBe(false)
  })

  it("skips keys that are not workspace API reads", () => {
    expect(shouldPersist(q(["nav-prefs"]))).toBe(false)
    expect(shouldPersist(q(["/auth/me"]))).toBe(false)
  })

  it("skips secrets, settings and files", () => {
    for (const path of [
      "/workspace/w1/app-keys",
      "/workspace/w1/webhooks",
      "/workspace/w1/integrations/shopify",
      "/workspace/w1/settings/payments",
      "/workspace/w1/invites",
      "/workspace/w1/storefront-connection",
      "/workspace/w1/invoices/i1/pdf",
    ])
      expect(shouldPersist(q([path])), path).toBe(false)
  })
})
