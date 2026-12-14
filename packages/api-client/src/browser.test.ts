import { afterEach, describe, expect, it, vi } from "vitest"
import {
  appOrigins,
  authorizationRequest,
  challenge,
  startSignIn,
  takeSignIn,
  takeReturnPath,
} from "./browser"
import { askFlowContext, askFlowHref } from "./ask-flow"

const office = "https://office.genesy.app"
const workspace = "0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a5b"

afterEach(() => vi.unstubAllGlobals())
describe("Office handoff", () => {
  it("uses S256 with the RFC 7636 example", async () => {
    expect(await challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")).toBe(
      "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    )
  })
  it.each(["flow", "field", "till"] as const)(
    "binds %s to its origin and consumes one state",
    async (client) => {
      const saved = new Map<string, string>()
      const origin = appOrigins("office", office)![client]
      const location = {
        origin,
        replace: vi.fn(),
        pathname: "/login",
        search: "",
        hash: "",
      }
      vi.stubGlobal("window", { location })
      vi.stubGlobal("history", { replaceState: vi.fn() })
      vi.stubGlobal("sessionStorage", {
        getItem: (k: string) => saved.get(k),
        setItem: (k: string, v: string) => saved.set(k, v),
        removeItem: (k: string) => saved.delete(k),
      })
      await startSignIn(client, "/orders?detail=1")
      const url = new URL(location.replace.mock.calls[0]![0])
      expect(url.origin).toBe(office)
      expect(url.search).not.toContain("orders")
      const request = authorizationRequest(office, url.search)!
      expect(authorizationRequest(office + ".example", url.search)).toBeNull()
      expect(
        authorizationRequest(office, url.search.replace(client, "evil"))
      ).toBeNull()
      const callback = new URL(request.callback("a".repeat(64)))
      expect(callback.origin).toBe(origin)
      expect(callback.search).toBe("")
      location.hash = callback.hash
      const grant = await takeSignIn(client)
      if (!grant || grant === "anonymous") throw Error("Missing grant")
      expect(await challenge(grant.verifier)).toEqual(request.challenge)
      expect(takeReturnPath()).toBe("/orders?detail=1")
      expect(await takeSignIn(client)).toBe("anonymous")
    }
  )
  it("passes only allowlisted app and topic IDs, never path data", () => {
    const url = new URL(
      askFlowHref("office", office, "/settings/shipping", workspace)!
    )
    expect(askFlowContext(url.hash)).toEqual({
      app: "office",
      topic: "shipping",
      workspace,
    })
    expect(
      askFlowHref("office", office, "/orders/private-customer", workspace)
    ).not.toContain("private-customer")
    expect(askFlowContext("#ask=till&topic=shipping")).toBeNull()
    expect(
      askFlowContext("#ask=field&topic=field_register&workspace=unknown")
    ).toBeNull()
    expect(askFlowHref("office", "https://bad.test", "/")).toBeNull()
  })
})
