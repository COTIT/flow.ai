import type { Metadata, Viewport } from "next"
import { NextIntlClientProvider } from "next-intl"
import { getLocale } from "next-intl/server"
import { headers } from "next/headers"

import "@sayla/ui/globals.css"
import "@sayla/ui/sayla.css"
import "./till.css"
import { QueryProvider } from "@sayla/api-client/query-provider"
import { ServiceWorker } from "@sayla/ui/components/service-worker"
import { fontSans } from "@sayla/ui/lib/fonts"
import { pwaMetadata, pwaViewport } from "@sayla/ui/lib/pwa"
import { cn } from "@sayla/ui/lib/utils"
import { ThemeProvider } from "@/components/theme-provider"
import { TillProvider } from "@/components/till-provider"

export const metadata: Metadata = {
  title: "Sayla Till",
  ...pwaMetadata("Till"),
}

export const viewport: Viewport = pwaViewport

export default async function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode
}>) {
  const locale = await getLocale()
  // Set by proxy.ts; next-themes' inline script needs it to pass the CSP.
  const nonce = (await headers()).get("x-nonce") ?? undefined
  return (
    <html
      lang={locale}
      suppressHydrationWarning
      className={cn("font-sans antialiased", fontSans.variable)}
    >
      <body className="theme-glass theme-sayla till-app">
        <NextIntlClientProvider>
          <ThemeProvider nonce={nonce}>
            <QueryProvider>
              <TillProvider>{children}</TillProvider>
            </QueryProvider>
          </ThemeProvider>
        </NextIntlClientProvider>
        <ServiceWorker />
      </body>
    </html>
  )
}
