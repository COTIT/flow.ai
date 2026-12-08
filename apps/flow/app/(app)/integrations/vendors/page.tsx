"use client"

import { useLocale, useTranslations } from "next-intl"

import { useVendorDedupeScreen } from "@verzo/api-client/vendor-dedupe"
import { VendorDedupeScreen } from "@verzo/ui/components/integrations/vendor-dedupe"
import type {
  PartyView,
  VendorDedupeRunView,
  VendorDedupeSummaryView,
} from "@verzo/ui/components/integrations/vendor-dedupe-types"
import { WorkflowPage } from "@/components/workflows/workflow-page"
import { HubLink, NeedsYou } from "@/components/workflows/screen-extras"
import { suggestedLinks } from "@/lib/needs-you"

/** Group vendors (WF-14) in Flow: one supplier in every ERP, and supplier bills booked twice. */
export default function GroupVendorsPage() {
  const t = useTranslations("vendorDedupe")
  const locale = useLocale()
  const s = useVendorDedupeScreen<
    PartyView,
    VendorDedupeSummaryView,
    VendorDedupeRunView
  >()
  const parties = s.vendors.data?.data
  const run = s.detail.data?.data
  // A run still reading has no final list of bills yet; count it once it is done.
  const bills = run && run.status !== "running" ? run.candidates.length : 0
  const links = parties ? suggestedLinks(parties) : 0
  return (
    <WorkflowPage title={t("title")} intro={t("intro")}>
      <HubLink label={t("flowPage.back")} />
      <NeedsYou
        lead={t("flowPage.lead")}
        none={t("flowPage.none")}
        items={
          parties && s.runs.data && (run || !s.selected)
            ? [
                ...(links ? [t("flowPage.links", { n: links })] : []),
                ...(bills ? [t("flowPage.bills", { n: bills })] : []),
              ]
            : null
        }
      />
      <VendorDedupeScreen s={s} t={t} locale={locale} />
    </WorkflowPage>
  )
}
