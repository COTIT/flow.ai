import type { MetadataRoute } from "next"
import { locales } from "@sayla/i18n/locales"
import { languagesFor, pageUrl } from "@/lib/seo"
import { pages } from "@/lib/site"

export default function sitemap(): MetadataRoute.Sitemap {
  return pages.flatMap((page) =>
    locales.map((locale) => ({
      url: pageUrl(locale, page),
      changeFrequency: "monthly" as const,
      alternates: { languages: languagesFor(page) },
    }))
  )
}
