import { useLocale, useTranslations } from "next-intl"

import type { StorefrontPublishedDesign } from "@verzo/api-client/model"
import { StorefrontPage } from "@verzo/ui/components/storefront-page"

import LegacyHomePage, { type LegacyHomeData } from "@/components/legacy-home"
import { TraceForm } from "@/components/trace-form"

/** What the home page fetched; also what a revisit saves in the browser. */
export type HomeData =
  | { mode: "legacy"; legacy: LegacyHomeData }
  | { mode: "design"; design: StorefrontPublishedDesign }

/**
 * Published promotional body (native passport lookup stays outside it), else the legacy
 * home. Not async: the server page and the saved view in loading.tsx render the same markup.
 */
export function HomeView({ data, base }: { data: HomeData; base: string }) {
  const t = useTranslations()
  const locale = useLocale()
  if (data.mode === "legacy") return <LegacyHomePage data={data.legacy} />
  return (
    <>
      <div data-shop-document>
        <StorefrontPage
          document={data.design.document}
          collections={data.design.collections}
          locale={locale}
          basePath={base}
          labels={{
            inStock: t("product.inStock"),
            low: t("product.low"),
            soldOut: t("product.soldOut"),
            imageSoon: t("product.imageSoon"),
            emptyProducts: t("catalog.empty"),
            shopCta: t("content.shopCta"),
          }}
        />
      </div>
      <TraceForm base={base} className="glass-strong" />
    </>
  )
}
