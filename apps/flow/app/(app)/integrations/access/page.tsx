"use client"

import { useLocale, useTranslations } from "next-intl"

import { useAccessReviewScreen } from "@verzo/api-client/access-review"
import { AccessReviewScreen } from "@verzo/ui/components/integrations/access-review"
import type { EntityView } from "@verzo/ui/components/integrations/intercompany-types"
import type {
  AccessReviewRunView,
  AccessReviewSummaryView,
  AccessRightsInputView,
  AccessRightsView,
  PartyView,
} from "@verzo/ui/components/integrations/access-review-types"
import { WorkflowPage } from "@/components/workflows/workflow-page"
import { HubLink, NeedsYou } from "@/components/workflows/screen-extras"
import { suggestedLinks } from "@/lib/needs-you"

/** Access review (WF-19) in Flow: people holding rights that must not go together, across every ERP. */
export default function AccessReviewPage() {
  const t = useTranslations("accessReview")
  const locale = useLocale()
  const s = useAccessReviewScreen<
    AccessRightsView,
    AccessRightsInputView,
    EntityView,
    PartyView,
    AccessReviewSummaryView,
    AccessReviewRunView
  >()
  const people = s.people.data?.data
  const run = s.detail.data?.data
  const conflicts = run && run.status !== "running" ? run.lines.length : 0
  const links = people ? suggestedLinks(people) : 0
  return (
    <WorkflowPage title={t("title")} intro={t("intro")}>
      <HubLink label={t("flowPage.back")} />
      <NeedsYou
        lead={t("flowPage.lead")}
        none={t("flowPage.none")}
        items={
          people && s.runs.data && (run || !s.selected)
            ? [
                ...(links ? [t("flowPage.links", { n: links })] : []),
                ...(conflicts
                  ? [t("flowPage.conflicts", { n: conflicts })]
                  : []),
              ]
            : null
        }
      />
      <AccessReviewScreen s={s} t={t} locale={locale} />
    </WorkflowPage>
  )
}
