import { describe, expect, it } from "vitest"
import { buyAgain, safeFileUrl, trackingTone } from "./shipping"

describe("shipping presentation", () => {
  it("opens only http(s) label files", () => {
    expect(safeFileUrl("https://files.example/label.pdf?sig=1")).toBe(
      "https://files.example/label.pdf?sig=1"
    )
    expect(safeFileUrl("http://localhost:9000/l.zpl")).toBe(
      "http://localhost:9000/l.zpl"
    )
    for (const url of ["javascript:alert(1)", "data:text/html,x", "nope", null])
      expect(safeFileUrl(url)).toBeNull()
  })
  it("tones a tracking status, exceptions in red", () => {
    expect(trackingTone("delivered")).toBe("teal")
    expect(trackingTone("in_transit")).toBe("slate")
    expect(trackingTone("out_for_delivery")).toBe("gold")
    for (const s of ["return_to_sender", "failure", "error", "cancelled"])
      expect(trackingTone(s)).toBe("red")
    expect(trackingTone("something_new")).toBe("slate")
  })
  it("offers Buy again only when the server found no postage (503)", () => {
    expect(buyAgain({ response: { status: 503 } })).toBe(true)
    expect(buyAgain({ response: { status: 409 } })).toBe(false)
    expect(buyAgain({ response: { status: 422 } })).toBe(false)
    // No reply at all: the outcome is unknown, so never offer a second purchase.
    expect(buyAgain(new Error("network"))).toBe(false)
    expect(buyAgain(null)).toBe(false)
  })
})
