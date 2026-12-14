import type { Metadata, Viewport } from "next"
import { NextIntlClientProvider } from "next-intl"
import { getLocale } from "next-intl/server"
import { headers } from "next/headers"

import "@sayla/ui/globals.css"
import "@sayla/voice/styles/voice.css"
import { QueryProvider } from "@sayla/api-client/query-provider"
import "./sayla.css"

import { OfflineNavigation } from "@/components/offline-navigation"
import { ThemeProvider } from "@/components/theme-provider"

export const metadata: Metadata = { title: "Sayla Flow" }

export const viewport: Viewport = {
  width: "device-width",
  initialScale: 1,
  viewportFit: "cover",
}

export default async function RootLayout({
  children,
}: Readonly<{ children: React.ReactNode }>) {
  const locale = await getLocale()
  // Set by proxy.ts; next-themes' inline script needs it to pass the CSP.
  const nonce = (await headers()).get("x-nonce") ?? undefined
  return (
    <html lang={locale} suppressHydrationWarning className="antialiased">
      <body className="theme-glass sayla">
        <NextIntlClientProvider>
          <ThemeProvider nonce={nonce}>
            <QueryProvider scoped>{children}</QueryProvider>
            <OfflineNavigation />
          </ThemeProvider>
        </NextIntlClientProvider>
      </body>
    </html>
  )
}
