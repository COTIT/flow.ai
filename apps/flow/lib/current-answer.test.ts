import { expect, it } from "vitest"
import type { TranscriptRow } from "@sayla/voice/lib/helpers"
import { currentAnswer } from "./current-answer"

it("keeps the latest product snapshot and ignores late results and links from an older request", () => {
  const list: TranscriptRow = {
    id: "first",
    role: "result",
    text: "",
    requestId: "products",
    views: [{ kind: "records", resource: "products", total: 23, href: "/products", rows: [] }],
  }
  const latest = { ...list, id: "latest" }
  const rows: TranscriptRow[] = [
    { id: "u", role: "user", text: "Show products", requestId: "products" },
    list,
    latest,
    { ...list, id: "late", requestId: "orders" },
    { id: "link", role: "link", text: "Orders", href: "/orders", requestId: "orders" },
  ]
  expect(currentAnswer(rows)).toEqual({ result: latest, links: [] })
  expect(currentAnswer([...rows, { id: "next", role: "user", text: "Help" }]).result).toBeUndefined()
})
