import type { NextConfig } from "next"
import createNextIntlPlugin from "next-intl/plugin"

import { securityHeaders } from "@sayla/security/headers"

// shortcut: localhost default for dev; every deploy must set API_URL.
const apiUrl = process.env.API_URL ?? "http://localhost:8080/v1"

const nextConfig: NextConfig = {
  output: process.env.NEXT_OUTPUT === "standalone" ? "standalone" : undefined,
  // The full-stack e2e harness builds to its own folder (packages/e2e/STACK.md).
  distDir: process.env.NEXT_DIST_DIR ?? ".next",
  // One id per build: the saved query cache (QueryProvider `persist`) is dropped when it changes.
  env: { NEXT_PUBLIC_BUILD_ID: String(Date.now()) },
  transpilePackages: [
    "@sayla/ui",
    "@sayla/api-client",
    "@sayla/i18n",
    "@sayla/security",
    "@sayla/voice",
  ],
  headers: async () => [{ source: "/:path*", headers: securityHeaders }],
  // The browser calls same-origin /v1 and Next forwards it: the backend sends no CORS headers.
  rewrites: async () => [
    { source: "/v1/:path*", destination: `${apiUrl}/:path*` },
  ],
}

export default createNextIntlPlugin()(nextConfig)
