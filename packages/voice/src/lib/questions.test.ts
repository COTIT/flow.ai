import { describe, expect, it } from "vitest"

import {
  parseQuestions,
  rememberCandidates,
  type Candidates,
} from "./questions"

const products = [
  { id: "small", label: "Honey 250g", detail: "HNY-250" },
  { id: "large", label: "Honey 500g", detail: "HNY-500" },
]
const query = (
  entry: object,
  candidates: Candidates = { products },
  request = "Honey"
) =>
  parseQuestions(
    JSON.stringify([{ question: "Which one?", ...entry }]),
    candidates,
    request
  )?.[0]

describe("Flow questions", () => {
  it.each([
    "Paste your EasyPost API key",
    "Wat is je API-sleutel?",
    "Weka ufunguo wa API hapa",
  ])("refuses credential collection in a question card", (question) => {
    expect(query({ question })).toBeUndefined()
  })

  it("ranks only verified IDs and gives no recommendation on a tie", () => {
    const item = query({
      resource: "products",
      ids: ["invented", "large", "large"],
    })
    expect(item?.rows).toEqual([products[1], products[0]])
    expect(query({ resource: "orders", ids: ["small"] })?.rows).toEqual([])
  })

  it("prefers a unique match from the request over the model's ranking", () => {
    const item = query(
      { resource: "products", ids: ["small"] },
      { products },
      "Find HNY-500"
    )
    expect(item?.rows[0]).toMatchObject({
      id: "large",
      evidence: "match",
      matched: "hny · 500",
    })
    expect(item?.rows[1]?.evidence).toBeUndefined()
  })

  it("uses the verified warehouse default only when nothing matches, clears a failed refresh", () => {
    const candidates: Candidates = {}
    rememberCandidates(candidates, "warehouses_list", {
      status: "completed",
      data: {
        data: [
          { id: "a", name: "South", default_warehouse: false },
          { id: "b", name: "North", default_warehouse: true },
          { id: "x", name: "", default_warehouse: true },
        ],
      },
    })
    const warehouse = { resource: "warehouses" }
    expect(query(warehouse, candidates)?.rows[0]).toMatchObject({
      label: "North",
      evidence: "default",
    })
    expect(query(warehouse, candidates, "At South")?.rows[0]).toMatchObject({
      label: "South",
      evidence: "match",
    })
    rememberCandidates(candidates, "warehouses_list", { status: "failed" })
    expect(query(warehouse, candidates)?.rows).toEqual([])
  })

  it("allows plain questions or local stock choices, never arbitrary options or action parameters", () => {
    expect(query({})?.rows).toEqual([])
    for (const choices of ["stock_change", "output", "date_range", "setup"])
      expect(query({ choices })?.choices).toBe(choices)
    for (const fields of [
      { choices: ["Pay now"] },
      { options: ["Approve"] },
      { question: " " },
      { ids: ["small"] },
      { resource: "staff" },
      { question: "a".repeat(241) },
      { resource: "orders", ids: [42] },
      { resource: "lots", choices: "stock_change" },
    ])
      expect(query(fields)).toBeUndefined()
    for (const raw of [
      undefined,
      "[]",
      "bad",
      JSON.stringify(Array(6).fill({ question: "Which?" })),
    ])
      expect(parseQuestions(raw, {}, "")).toBeNull()
  })
})
