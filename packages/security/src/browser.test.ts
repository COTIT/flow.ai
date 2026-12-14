import { createHash } from "node:crypto"
import { it, expect } from "vitest"
import { serverAuthorization } from "./browser"

it("requires a matching cookie and reference on the requested app", () => {
  const plain = "a".repeat(64)
  const hash = createHash("sha256")
    .update("sayla:flow:" + plain)
    .digest("hex")
  const request = new Request("https://flow.test/api/voice/session", {
    headers: {
      authorization: "Bearer browser.flow." + hash,
      cookie: "other=1; __Host-sayla-flow=" + plain,
    },
  })
  expect(serverAuthorization(request, "flow")).toBe("Bearer " + plain)
  expect(serverAuthorization(request, "office")).toBe("")
  request.headers.set("cookie", "__Host-sayla-flow=" + "b".repeat(64))
  expect(serverAuthorization(request, "flow")).toBe("")
  request.headers.set("authorization", "Bearer standalone")
  expect(serverAuthorization(request, "flow")).toBe("Bearer standalone")
})
