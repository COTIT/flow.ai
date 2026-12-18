// Build docs/api/routes.md: every route in openapi.json with its access rule, inputs and answers.
// Run: node scripts/api-routes.mjs (writes the file) or import { render } for the freshness test.
import { readdirSync, readFileSync, writeFileSync } from "node:fs"
import { fileURLToPath } from "node:url"

const at = (path) => fileURLToPath(new URL(path, import.meta.url))
export const target = at("../docs/api/routes.md")
const docsDir = at("../docs/api/")
const methods = ["get", "post", "put", "patch", "delete"]

const refName = (schema) =>
  schema?.$ref?.split("/").pop() ??
  (schema?.type === "array" && schema.items
    ? refName(schema.items) + "[]"
    : undefined)
// Docs write ids as {order} or :id; compare paths with every placeholder flattened.
const flat = (path) =>
  path.replace(/\{[^}]+\}|:[a-z_]+/g, "{}").replace(/\/+$/, "")
// First sentence on one line, so a long spec description stays scannable.
const brief = (text = "") => {
  const line = text.replace(/\s+/g, " ").trim()
  const end = line.search(/(?<=[.!?])\s/)
  return (
    end > 0 && end < 220 ? line.slice(0, end) : line.slice(0, 220)
  ).replace(/\|/g, "\\|")
}

function access(operation, rule) {
  const schemes = (operation.security ?? []).flatMap((entry) =>
    Object.keys(entry)
  )
  const who = !schemes.length
    ? "public"
    : [...new Set(schemes)]
        .map(
          (name) =>
            ({ bearer: "user token", app_key: "app key" })[name] ??
            name.replace(/_/g, " ")
        )
        .join(" + ")
  const needs = [
    ...(rule?.allOf ?? []).map((p) => "`" + p + "`"),
    rule?.anyOf?.length
      ? "one of " + rule.anyOf.map((p) => "`" + p + "`").join(", ")
      : "",
    rule?.roleAnyOf?.length
      ? "farm role " + rule.roleAnyOf.map((p) => "`" + p + "`").join(" or ")
      : "",
  ].filter(Boolean)
  return who + (needs.length ? "; permission " + needs.join(" and ") : "")
}

function contracts() {
  // Longest paths first, so /orders/{}/shipments finds shipments.md before orders.md.
  return readdirSync(docsDir)
    .filter((name) => name.endsWith(".md") && name !== "routes.md")
    .sort()
    .map((name) => ({
      name,
      paths: new Set(
        [
          ...readFileSync(docsDir + name, "utf8").matchAll(
            /\/[A-Za-z0-9_\-/{}:.]+/g
          ),
        ].map(([p]) => flat(p.replace(/^\/v1/, "").replace(/[.,:]+$/, "")))
      ),
    }))
}

function contractFor(path, tag, files) {
  const full = flat(path)
  const tail = full.replace(/^\/workspace\/\{\}/, "")
  const exact = files.filter(
    (f) => f.paths.has(full) || (tail && f.paths.has(tail))
  )
  const found = exact.length
    ? exact
    : tail.length > 1
      ? files.filter((f) => [...f.paths].some((p) => p.endsWith(tail)))
      : []
  // The feature's own file first: named after the tag, else after a word in the path.
  const rank = ({ name }) => {
    const stem = name.slice(0, -3)
    return stem === tag.replace(/_/g, "-")
      ? 0
      : path.includes("/" + stem)
        ? 1
        : 2
  }
  return found
    .sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name))
    .slice(0, 2)
}

export function render(spec, catalog) {
  const rules = new Map(catalog.map((entry) => [entry.id, entry.authorization]))
  const files = contracts()
  const groups = new Map()
  let total = 0
  let linked = 0
  for (const [path, item] of Object.entries(spec.paths))
    for (const method of methods) {
      const operation = item[method]
      if (!operation) continue
      total++
      const rule = rules.get(operation.operationId)
      const fields = (place) =>
        (operation.parameters ?? [])
          .filter(
            (p) =>
              p.in === place && !(place === "path" && p.name === "workspace")
          )
          .map(
            (p) =>
              "`" +
              p.name +
              "`" +
              (p.required && place !== "path" ? " (required)" : "")
          )
          .join(", ")
      const body = Object.entries(operation.requestBody?.content ?? {})
        .map(
          ([media, { schema }]) =>
            (refName(schema) ? "`" + refName(schema) + "`" : "inline") +
            " as " +
            media
        )
        .join(", ")
      const answers = Object.entries(operation.responses ?? {})
        .map(([status, response]) => {
          const schema = Object.values(response.content ?? {})[0]?.schema
          return status + (refName(schema) ? " `" + refName(schema) + "`" : "")
        })
        .join(", ")
      const docs = contractFor(path, operation.tags?.[0] ?? "other", files)
      if (docs.length) linked++
      const bullets = [
        "- Operation: `" + operation.operationId + "`",
        "- Access: " + access(operation, rule),
        ...(rule?.predicates ?? []).map((p) => "- Rule: " + brief(p)),
        fields("path") && "- Path: " + fields("path"),
        fields("query") && "- Query: " + fields("query"),
        fields("header") && "- Headers: " + fields("header"),
        body && "- Body: " + body,
        answers && "- Answers: " + answers,
        "- Contract: " +
          (docs.length
            ? docs.map((f) => "[" + f.name + "](" + f.name + ")").join(", ")
            : "spec only (`openapi.json`)"),
      ].filter(Boolean)
      const lines = [
        "### `" + method.toUpperCase() + " /v1" + path + "`",
        "",
        brief(operation.summary) +
          (operation.description ? " " + brief(operation.description) : ""),
        "",
        ...bullets,
        "",
      ]
      const tag = operation.tags?.[0] ?? "other"
      groups.set(tag, [...(groups.get(tag) ?? []), lines.join("\n")])
    }
  const tags = [...groups.keys()].sort()
  return [
    "# Route reference",
    "",
    "Every route of the Sayla API, generated from `openapi.json` and the operation catalog. Do not edit by hand: run `node scripts/api-routes.mjs` in `apps/api`. `scripts/api-routes.test.mjs` fails when this file is stale.",
    "",
    "Think of it as the index at the back of a book: one entry per route with who may call it, what it takes and what it answers. The chapter that explains the rules is the linked contract file. Request and response shapes named here are defined in `openapi.json` under `components.schemas`.",
    "",
    total +
      " routes in " +
      tags.length +
      " groups. " +
      linked +
      " link to a written contract; the other " +
      (total - linked) +
      " are described here and in the spec only.",
    "",
    "Every path is under `/v1`. `{workspace}` is the workspace id and is left out of the Path lines. Errors follow `conventions.md`.",
    "",
    "## Groups",
    "",
    tags
      .map(
        (tag) =>
          "- [" +
          tag +
          "](#" +
          tag.replace(/_/g, "-") +
          ") (" +
          groups.get(tag).length +
          ")"
      )
      .join("\n"),
    "",
    ...tags.flatMap((tag) => [
      "## " + tag.replace(/_/g, "-"),
      "",
      ...groups.get(tag),
    ]),
  ].join("\n")
}

export const build = () =>
  render(
    JSON.parse(readFileSync(at("../openapi.json"), "utf8")),
    JSON.parse(
      readFileSync(at("../../office/lib/voice/catalog.generated.json"), "utf8")
    )
  )

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  writeFileSync(target, build())
  console.log("wrote " + target)
}
