// docs/api/routes.md must match what openapi.json and the operation catalog say today.
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import test from "node:test"
import { build, render, target } from "./api-routes.mjs"

test("the committed route reference is current and lists every route once", () => {
  const spec = JSON.parse(
    readFileSync(new URL("../openapi.json", import.meta.url), "utf8")
  )
  const fresh = build()
  assert.equal(
    readFileSync(target, "utf8"),
    fresh,
    "run: node scripts/api-routes.mjs"
  )
  const routes = Object.entries(spec.paths).flatMap(([path, item]) =>
    ["get", "post", "put", "patch", "delete"]
      .filter((m) => item[m])
      .map((m) => "### `" + m.toUpperCase() + " /v1" + path + "`")
  )
  const headings = fresh.split("\n").filter((line) => line.startsWith("### "))
  assert.deepEqual([...headings].sort(), [...routes].sort())
  assert.equal(new Set(headings).size, headings.length)
})

test("an entry states access, inputs and answers, and never invents a contract link", () => {
  const out = render(
    {
      paths: {
        "/workspace/{workspace}/things/{thing}": {
          patch: {
            operationId: "things_update",
            summary: "Change a thing. Second sentence is dropped.",
            tags: ["things"],
            security: [{ bearer: [] }],
            parameters: [
              { in: "path", name: "workspace", required: true },
              { in: "path", name: "thing", required: true },
              { in: "query", name: "dry_run" },
              { in: "header", name: "Idempotency-Key", required: true },
            ],
            requestBody: {
              content: {
                "application/json": {
                  schema: { $ref: "#/components/schemas/ThingInput" },
                },
              },
            },
            responses: {
              200: {
                content: {
                  "application/json": {
                    schema: { $ref: "#/x/Envelope_Thing" },
                  },
                },
              },
              404: {},
            },
          },
        },
        "/healthz": {
          get: {
            operationId: "healthz",
            summary: "Liveness",
            responses: { 200: {} },
          },
        },
      },
    },
    [
      {
        id: "things_update",
        authorization: {
          allOf: ["thing.update"],
          anyOf: ["a", "b"],
          roleAnyOf: [],
          predicates: ["Own rows only"],
        },
      },
    ]
  )
  for (const line of [
    "### `PATCH /v1/workspace/{workspace}/things/{thing}`",
    "Change a thing.",
    "- Access: user token; permission `thing.update` and one of `a`, `b`",
    "- Rule: Own rows only",
    "- Path: `thing`",
    "- Query: `dry_run`",
    "- Headers: `Idempotency-Key` (required)",
    "- Body: `ThingInput` as application/json",
    "- Answers: 200 `Envelope_Thing`, 404",
    "- Contract: spec only (`openapi.json`)",
    "- Access: public",
  ])
    assert.ok(out.includes(line), line)
  assert.ok(!out.includes("Second sentence"))
})
