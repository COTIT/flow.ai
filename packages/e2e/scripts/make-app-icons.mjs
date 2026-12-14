// Renders the home-screen icons (PWA) for office, till and field from the logo SVGs.
// Run from the repo root after a logo change: node packages/e2e/scripts/make-app-icons.mjs
// Uses the Playwright Chromium the e2e suite already installs; outputs are committed.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs"
import { join } from "node:path"
import { chromium } from "@playwright/test"

const root = join(import.meta.dirname, "../../..")
const read = (p) => readFileSync(join(root, p), "utf8").replace(/^<\?xml[^>]*\?>/, "")

const mark = read("packages/ui/src/assets/sayla/mark.svg")
const apps = {
  office: { background: "#ffffff", logo: mark },
  till: { background: "#171a19", logo: mark },
  // The Ruaha drop only: its first three paths (x 0-171), centred in a 256 square; the
  // wordmark paths are dropped. On the field app's cream.
  field: {
    background: "#F5F3E5",
    logo: (() => {
      let n = 0
      return read("apps/field/public/ruaha-logo.svg")
        .replace(/viewBox="[^"]*"/, 'viewBox="-42.5 0 256 256"')
        .replace(/<path[^>]*\/>/g, (path) => (++n <= 3 ? path : ""))
    })(),
  },
}

// [file, size, share of the tile the logo may fill]. Maskable keeps to the 80% safe circle.
const icons = [
  ["icon-192.png", 192, 0.62],
  ["icon-512.png", 512, 0.62],
  ["icon-maskable-512.png", 512, 0.5],
  ["apple-touch-icon.png", 180, 0.62],
]

const browser = await chromium.launch()
const page = await browser.newPage()
// Field is RUAHA's own app: `node make-app-icons.mjs office till` re-renders only those.
const only = process.argv.slice(2)
for (const [app, { background, logo }] of Object.entries(apps)) {
  if (only.length && !only.includes(app)) continue
  const out = join(root, "apps", app, "public/icons")
  mkdirSync(out, { recursive: true })
  if (app === "office" || app === "till") {
    const favicon = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="12" fill="${background}"/>${logo.replace("<svg", '<svg x="4" y="4" width="56" height="56"')}</svg>\n`
    writeFileSync(join(root, "apps", app, "app/icon.svg"), favicon)
  }
  for (const [file, size, share] of icons) {
    await page.setViewportSize({ width: size, height: size })
    const box = Math.round(size * share)
    await page.setContent(
      `<body style="margin:0;width:${size}px;height:${size}px;background:${background};display:grid;place-items:center">` +
        `<div style="width:${box}px;height:${box}px">${logo.replace("<svg", '<svg width="100%" height="100%"')}</div></body>`
    )
    writeFileSync(join(out, file), await page.screenshot({ type: "png" }))
  }
  console.log(`${app}: ${icons.length} icons in apps/${app}/public/icons`)
}
await browser.close()
