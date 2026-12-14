import { execFileSync } from "node:child_process"
import { readFileSync } from "node:fs"
import assert from "node:assert/strict"

const git = (...args) =>
  execFileSync("git", args, { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 })
const migration = "apps/api/migrations/20261119200000_integrations.up.sql"
assert.equal(
  git("hash-object", migration).trim(),
  "8837843d7f6c9c6672e95a811de99840ff1a43d8"
)
const field = "verzo_correlation_id"
const sink = "apps/api/src/integrations/providers/erpnext/sink.rs"
assert.ok(
  readFileSync(sink, "utf8").includes('pub const FIELD: &str = "' + field + '"')
)
const legacy = /verzo(?!ek|nd|nn)/i
function check(file, text) {
  if (file === migration || file === "scripts/check-branding.mjs") return
  if (
    /^(apps\/api\/(CHANGELOG.md|docs\/api\/(customer-returns|ic-orders).md|src\/(integrations\/providers\/erpnext\/|workflows\/wf(13|16|22)_))|docs\/integrations\/|docs\/branding-compatibility.md)/.test(
      file
    )
  )
    text = text.replaceAll(field, "")
  if (file.startsWith("docs/integrations/"))
    text = text.replace(
      /-d verzo\b|DATABASE=verzo\b|\^verzo\$|`verzo`|verzo-wf01-sandbox|verzo-wf02-07-plan|verzo-bot@example.test|verzo-l1[127]|~\/\.verzo\b|verzo-(?:(?:read|write|dispatch)-bot|ns-ec\.(?:pk8\.pem|key|crt)|odoo(?:-db|-data)?|erpnext)\b/g,
      ""
    )
  if (file === "apps/api/src/main.rs")
    text = text.replace('.replace("verzo_360_api", "sayla_360_api")', "")
  if (
    [
      "packages/e2e/src/brand.ts",
      "packages/i18n/src/brand.test.ts",
      "apps/office/lib/voice/help.test.ts",
    ].includes(file)
  )
    text = text.replace(/\\bverzo\\b/gi, "")
  if (legacy.test(file) || legacy.test(text)) {
    console.error(file)
    process.exitCode = 1
  }
}
for (const file of git("ls-files", "-z").split("\0").filter(Boolean)) {
  const content = readFileSync(file)
  if (!content.includes(0)) check(file, content.toString())
}
