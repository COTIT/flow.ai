import { it, expect } from "vitest"
import { metrics, propose, readTiles, tile } from "./dashboard"
const start = readTiles(null, metrics)
it("previews several edits without changing saved tiles", () => {
  const draft = propose(
    start,
    metrics,
    "Show monthly sales as bars, put stock first and remove orders"
  )
  expect(draft?.map((x) => x.metric)).toEqual([
    "stock.below_minimum",
    "sales.gross",
    "invoices.overdue",
  ])
  expect(draft?.[1]).toMatchObject({ period: "this_month", type: "bar_chart" })
  expect(start[0]?.type).toBe("line_chart")
})
it("rejects unsupported or inaccessible edits and invalid storage", () => {
  expect(propose(start, metrics, "show stock as bars")).toBeNull()
  expect(
    propose(start, ["sales.gross"], "show monthly sales and remove orders")
  ).toBeNull()
  expect(readTiles(JSON.stringify(start), ["orders.pending"])).toEqual([
    tile("orders.pending"),
  ])
  expect(readTiles("bad", metrics)).toEqual(start)
  expect(propose([tile("orders.pending")], metrics, "remove orders")).toBeNull()
})

it("distinguishes dates from order names and rejects unsupported ranges", () => {
  expect(propose(start, metrics, "remove today")).toBeNull()
  expect(propose(start, metrics, "show sales today")?.[0]?.period).toBe("today")
  expect(propose(start, metrics, "mauzo jana")?.[0]?.period).toBe("yesterday")
  expect(propose(start, metrics, "sales last month as bars")).toBeNull()
  expect(propose(start, metrics, "sales last 17 days as bars")).toBeNull()
})
