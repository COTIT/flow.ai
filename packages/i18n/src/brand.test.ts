import { readdirSync, readFileSync, statSync } from "node:fs"
import { join, relative } from "node:path"
import { describe, expect, it } from "vitest"

// The product is "Sayla" by "Just say la." (2026-11-30); the old platform name must not come back
// in anything people read. Field is RUAHA's own app and is left out. Code names (@sayla/*) are fine.
const root = join(import.meta.dirname, "../../..")
const OLD = /\bVerzo\b/

function walk(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name)
    return statSync(path).isDirectory() ? walk(path) : [path]
  })
}

const messages = [
  ...["flow", "office", "shop", "till", "landing"].map((app) => join(root, "apps", app, "messages")),
  join(root, "packages/i18n/messages"),
].flatMap((dir) => walk(dir).filter((f) => f.endsWith(".json")))

const metadata = [
  ...["flow", "office", "shop", "till", "landing"].flatMap((app) =>
    ["app/layout.tsx", "app/manifest.ts", "app/icon.svg"].map((f) => join(root, "apps", app, f))
  ),
  join(root, "apps/landing/lib/seo.ts"),
  join(root, "deploy/assistant-agent.template.json"),
  // OpenAPI text reaches people through API docs and the voice agent's tool catalog.
  join(root, "apps/api/openapi.json"),
].filter((f) => {
  try {
    return statSync(f).isFile()
  } catch {
    return false
  }
})

/** Every string value in a JSON document, with its key path. */
function strings(value: unknown, path = ""): [string, string][] {
  if (typeof value === "string") return [[path, value]]
  if (value && typeof value === "object")
    return Object.entries(value).flatMap(([k, v]) => strings(v, path ? `${path}.${k}` : k))
  return []
}

describe("brand name", () => {
  it("finds the message files", () => {
    expect(messages.length).toBeGreaterThan(10)
    expect(metadata.length).toBeGreaterThan(5)
  })

  it.each(messages.map((f) => [relative(root, f), f]))("%s rejects the previous brand", (_, file) => {
    const hits = strings(JSON.parse(readFileSync(file, "utf8"))).filter(([, s]) => OLD.test(s))
    expect(hits).toEqual([])
  })

  it.each(metadata.map((f) => [relative(root, f), f]))("%s rejects the previous brand", (_, file) => {
    const hits = readFileSync(file, "utf8")
      .split("\n")
      .filter((line) => OLD.test(line) && !line.includes("@sayla/"))
    expect(hits).toEqual([])
  })
})
