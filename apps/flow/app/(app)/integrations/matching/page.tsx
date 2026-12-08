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
import { WorkflowPage } from "@/components/workflows/workflow-page"

/** PO, receipt and bill matching (WF-02) in Flow: ordered, received and billed per Odoo PO line. */
export default function MatchingPage() {
  const t = useTranslations("matching")
  const locale = useLocale()
  const s = useMatchingScreen<
    MatchSummaryView,
    MatchDetailView,
    ReviewCaseView
  >()
  return (
    <WorkflowPage title={t("title")} intro={t("intro")} say={t("say")}>
      <MatchingScreen
        s={{
          ...s,
          result: s.result as MatchResult | null,
          setResult: (r) => s.setResult(r),
        }}
        t={t}
        locale={locale}
      />
    </WorkflowPage>
  )
}
