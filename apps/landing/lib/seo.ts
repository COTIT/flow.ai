import type { Metadata, MetadataRoute } from "next"

import { paths, type Page } from "@/lib/site"
import { locales, type Locale } from "@sayla/i18n/locales"

/** The public address. Canonical and hreflang links always name it, also on staging (which is noindex). */
export const SITE = "https://genesy.app"

export const pageUrl = (locale: Locale, page: Page = "home") =>
  SITE + (paths[locale][page] === "/" ? "" : paths[locale][page])

export function languagesFor(page: Page) {
  return {
    ...Object.fromEntries(locales.map((l) => [l, pageUrl(l, page)])),
    "x-default": pageUrl("en", page),
  }
}
export const noindex = () => process.env.NOINDEX === "1"
type Details = { title: string; description: string }

export function pageMetadata(
  locale: Locale,
  { title, description }: Details,
  hidden: boolean,
  page: Page = "home"
): Metadata {
  const canonical = pageUrl(locale, page)
  const images = [
    {
      url: "/assets/share-" + locale + "-" + page + ".png",
      alt: title,
      width: 1200,
      height: 630,
    },
  ]
  return {
    title,
    description,
    alternates: { canonical, languages: languagesFor(page) },
    openGraph: {
      type: "website",
      siteName: "Sayla",
      title,
      description,
      url: canonical,
      locale,
      images,
    },
    twitter: { card: "summary_large_image", title, description, images },
    ...(hidden ? { robots: { index: false, follow: false } } : {}),
  }
}
export function structuredData(
  locale: Locale,
  page: Page,
  { title, description }: Details
) {
  const canonical = pageUrl(locale, page)
  const graph =
    page === "home"
      ? [
          {
            "@type": "WebSite",
            name: "Sayla",
            url: canonical,
            inLanguage: locale,
            publisher: { "@id": SITE + "/#organization" },
          },
          {
            "@type": "Organization",
            "@id": SITE + "/#organization",
            name: "Sayla",
            url: SITE,
          },
        ]
      : [
          {
            "@type": "WebPage",
            name: title,
            description,
            url: canonical,
            inLanguage: locale,
            breadcrumb: { "@id": canonical + "#breadcrumb" },
          },
          {
            "@type": "BreadcrumbList",
            "@id": canonical + "#breadcrumb",
            itemListElement: [
              {
                "@type": "ListItem",
                position: 1,
                name: "Sayla",
                item: pageUrl(locale),
              },
              {
                "@type": "ListItem",
                position: 2,
                name: title,
                item: canonical,
              },
            ],
          },
        ]
  return JSON.stringify({
    "@context": "https://schema.org",
    "@graph": graph,
  }).replaceAll("<", "\\u003c")
}

export function robotsRules(hidden: boolean): MetadataRoute.Robots {
  return hidden
    ? { rules: { userAgent: "*", disallow: "/" } }
    : { rules: { userAgent: "*", allow: "/" }, sitemap: `${SITE}/sitemap.xml` }
}
