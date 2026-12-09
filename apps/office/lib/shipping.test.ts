import { describe, expect, it } from "vitest"
import { buyAgain, buyPending, safeFileUrl, trackingTone } from "./shipping"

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
  it("offers Buy again only when the server checked and found no postage", () => {
    const err = (status: number, code?: string) => ({
      response: { status, data: { message: "m", code } },
    })
    expect(buyAgain(err(409, "check_done_no_postage"))).toBe(true)
    // 503: the purchase could not be confirmed yet; the next buy checks first, so no second purchase.
    expect(buyAgain(err(503))).toBe(false)
    expect(buyAgain(err(409, "stale_document"))).toBe(false)
    expect(buyAgain(err(422))).toBe(false)
    expect(buyAgain(new Error("network"))).toBe(false)
    expect(buyAgain(null)).toBe(false)
  })
  it("names a purchase still being confirmed", () => {
    expect(buyPending({ response: { status: 503 } })).toBe(true)
    expect(buyPending({ response: { status: 409 } })).toBe(false)
    expect(buyPending(null)).toBe(false)
  })
})
