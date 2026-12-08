import {
  blockedHandler,
  expectInjectedScriptBlocked,
  expectSecurityHeaders,
} from "../../src/security"
import { test } from "../../src/test"
import { FILES_ORIGIN } from "../../mock/fixtures.mjs"

test("pages carry a fresh-nonce CSP, nosniff and a referrer policy", async ({
  page,
}) => {
  // The files origin: the image cache reads image bytes from it (connectFiles).
  await expectSecurityHeaders(page, "/login", [
    FILES_ORIGIN,
    "https://api.elevenlabs.io",
    "wss://api.elevenlabs.io",
  ])
})

test.describe("injected markup", () => {
  test.use({ allow: blockedHandler })

  test("an inline handler is refused by the CSP and never runs", async ({
    page,
  }) => {
    await page.goto("/login")
    await expectInjectedScriptBlocked(page)
  })
})
