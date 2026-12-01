"use client"

import { useLocale, useTranslations } from "next-intl"

import { useVendorDedupeScreen } from "@verzo/api-client/vendor-dedupe"
import { VendorDedupeScreen } from "@verzo/ui/components/integrations/vendor-dedupe"
import type {
  PartyView,
  VendorDedupeRunView,
  VendorDedupeSummaryView,
} from "@verzo/ui/components/integrations/vendor-dedupe-types"
import { PageHead } from "@/components/list"

/** Group vendors (WF-14): one supplier in every ERP, and supplier bills booked twice. */
export default function GroupVendorsPage() {
  const t = useTranslations("vendorDedupe")
  const locale = useLocale()
  const s = useVendorDedupeScreen<
    PartyView,
    VendorDedupeSummaryView,
    VendorDedupeRunView
  >()
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <VendorDedupeScreen s={s} t={t} locale={locale} />
    </>
  )
}
