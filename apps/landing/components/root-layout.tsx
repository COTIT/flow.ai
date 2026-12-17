import type { Metadata } from "next"
import { NextIntlClientProvider } from "next-intl"
import { getTranslations, setRequestLocale } from "next-intl/server"
import { headers } from "next/headers"

import "@sayla/ui/globals.css"
import "@sayla/ui/sayla.css"
import "./landing.css"
import "./mobile.css"
import "./studio.css"
import "./chapters.css"
import "./integration.css"
import type { Locale } from "@sayla/i18n/locales"
import { fontSans } from "@sayla/ui/lib/fonts"
import { cn } from "@sayla/ui/lib/utils"
import { ThemeProvider } from "@/components/theme-provider"
import { noindex, pageMetadata, SITE } from "@/lib/seo"

/** The <html> shell both root layouts share: `/` (English) and `/nl`, `/sw`. */
export async function RootLayout({
  locale,
  children,
}: {
  locale: Locale
  children: React.ReactNode
}) {
  setRequestLocale(locale)
  // Set by proxy.ts; next-themes' inline script needs it to pass the CSP.
  const nonce = (await headers()).get("x-nonce") ?? undefined
  return (
    <html
      lang={locale}
      suppressHydrationWarning
      className={cn("font-sans antialiased", fontSans.variable)}
    >
      <body className="theme-glass theme-sayla">
        <NextIntlClientProvider>
          <ThemeProvider nonce={nonce}>{children}</ThemeProvider>
        </NextIntlClientProvider>
      </body>
    </html>
  )
}

/** Title, description, canonical, hreflang and share card of the landing page in one language. */
export async function localeMetadata(locale: Locale): Promise<Metadata> {
  const t = await getTranslations({ locale, namespace: "landing" })
  return {
    // The share image resolves against the host actually serving the page (e2e, staging).
    metadataBase: new URL(process.env.SITE_URL ?? SITE),
    ...pageMetadata(
      locale,
      { title: t("title"), description: t("description") },
      noindex()
    ),
  }
}
