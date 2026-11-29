"use client"

import { useLocale, useTranslations } from "next-intl"

import { useMatchingScreen } from "@verzo/api-client/matching"
import { MatchingScreen } from "@verzo/ui/components/integrations/matching"
import type {
  MatchDetailView,
  MatchResult,
  MatchSummaryView,
  ReviewCaseView,
} from "@verzo/ui/components/integrations/matching-types"
import { PageHead } from "@/components/list"

/** PO, receipt and bill matching: ordered, received and billed per Odoo PO line (WF-02). */
export default function MatchingPage() {
  const t = useTranslations("matching")
  const locale = useLocale()
  const s = useMatchingScreen<
    MatchSummaryView,
    MatchDetailView,
    ReviewCaseView
  >()
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <MatchingScreen
        s={{
          ...s,
          result: s.result as MatchResult | null,
          setResult: (r) => s.setResult(r),
        }}
        t={t}
        locale={locale}
      />
    </>
  )
}
