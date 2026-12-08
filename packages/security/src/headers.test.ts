import { readdirSync, readFileSync } from "node:fs"
import { join } from "node:path"
import { describe, expect, it } from "vitest"

import { contentSecurityPolicy, securityHeaders } from "./headers"

const directive = (csp: string, name: string) =>
  csp.split("; ").find((d) => d.startsWith(`${name} `))

describe("contentSecurityPolicy", () => {
  const csp = contentSecurityPolicy("abc123")

  it("allows the voice page to reach only ElevenLabs and its local audio workers", () => {
    const voice = contentSecurityPolicy("n", { voice: true })
    expect(directive(voice, "connect-src")).toBe(
      "connect-src 'self' https://api.elevenlabs.io wss://api.elevenlabs.io"
    )
    expect(directive(voice, "worker-src")).toBe("worker-src 'self' blob:")
    expect(directive(csp, "connect-src")).toBe("connect-src 'self'")
  })

  // 'strict-dynamic' drops 'self' from script-src, which a service worker falls back to.
  it("lets the app register its own service worker, and nothing else", () => {
    expect(directive(csp, "worker-src")).toBe("worker-src 'self'")
  })

  it("runs only scripts carrying this response's nonce (and what they load)", () => {
    expect(directive(csp, "script-src")).toBe(
      "script-src 'self' 'nonce-abc123' 'strict-dynamic'"
    )
  })

  it("never allows inline or eval'd script in production", () => {
    expect(directive(csp, "script-src")).not.toMatch(
      /unsafe-inline|unsafe-eval/
    )
  })

  it("refuses framing, plugins, base-tag and form hijacks", () => {
    expect(csp).toContain("frame-ancestors 'none'")
    expect(csp).toContain("object-src 'none'")
    expect(csp).toContain("base-uri 'self'")
    expect(csp).toContain("form-action 'self'")
    expect(csp).toContain("default-src 'self'")
  })

  it("opens the dev reload websocket only in development", () => {
    expect(directive(csp, "connect-src")).toBe("connect-src 'self'")
    expect(
      directive(contentSecurityPolicy("n", { dev: true }), "connect-src")
    ).toBe("connect-src 'self' ws:")
  })

  it("lets a page that must be embedded name who may frame it", () => {
    const shop = contentSecurityPolicy("n", {
      frameAncestors: "https://partner.example",
    })
    expect(shop).toContain("frame-ancestors https://partner.example")
  })

  it("lets images load from one exact file-storage origin", () => {
    expect(
      directive(
        contentSecurityPolicy("n", { imgSrc: "https://s3.eu.example.com" }),
        "img-src"
      )
    ).toBe("img-src 'self' blob: data: https://s3.eu.example.com")
  })

  it("lets scripts fetch that same origin only when asked (office image cache)", () => {
    const imgSrc = "https://s3.eu.example.com"
    expect(
      directive(contentSecurityPolicy("n", { imgSrc, connectFiles: true }), "connect-src")
    ).toBe("connect-src 'self' https://s3.eu.example.com")
    expect(directive(contentSecurityPolicy("n", { imgSrc }), "connect-src")).toBe(
      "connect-src 'self'"
    )
    expect(
      directive(
        contentSecurityPolicy("n", { imgSrc: "https://*.example.com", connectFiles: true }),
        "connect-src"
      )
    ).toBe("connect-src 'self'")
  })

  it.each([
    undefined,
    "",
    "https://*.example.com",
    "*",
    "https://files.example.com/bucket",
    "https://a.example.com https://b.example.com",
    "'unsafe-inline'",
    "javascript:alert(1)",
    "ftp://files.example.com",
  ])("adds nothing to img-src for %j", (imgSrc) => {
    expect(directive(contentSecurityPolicy("n", { imgSrc }), "img-src")).toBe(
      "img-src 'self' blob: data:"
    )
  })

  it("allows eval only in development, for React's dev tooling", () => {
    expect(
      directive(contentSecurityPolicy("n", { dev: true }), "script-src")
    ).toContain("'unsafe-eval'")
  })
})

describe("securityHeaders", () => {
  it("stops MIME sniffing and full-URL referrers", () => {
    expect(securityHeaders).toEqual(
      expect.arrayContaining([
        { key: "X-Content-Type-Options", value: "nosniff" },
        { key: "Referrer-Policy", value: "strict-origin-when-cross-origin" },
      ])
    )
  })
})

// Build check: every Next app wires the shared proxy and headers.
const apps = join(import.meta.dirname, "../../../apps")
const nextApps = readdirSync(apps).filter((a) => {
  try {
    return readFileSync(join(apps, a, "package.json"), "utf8").includes(
      '"next"'
    )
  } catch {
    return false
  }
})

describe.each(nextApps)("app %s", (app) => {
  it("sends the CSP from proxy.ts", () => {
    expect(readFileSync(join(apps, app, "proxy.ts"), "utf8")).toContain(
      "@verzo/security/proxy"
    )
  })

  it("sends the static security headers from next.config.ts", () => {
    const config = readFileSync(join(apps, app, "next.config.ts"), "utf8")
    expect(config).toContain("@verzo/security/headers")
    expect(config).toMatch(/headers:\s*async/)
  })
})
