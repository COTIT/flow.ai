"use client"

import { useLocale, useTranslations } from "next-intl"

import { useAccessReviewScreen } from "@sayla/api-client/access-review"
import { AccessReviewScreen } from "@sayla/ui/components/integrations/access-review"
import type { EntityView } from "@sayla/ui/components/integrations/intercompany-types"
import type {
  AccessReviewRunView,
  AccessReviewSummaryView,
  AccessRightsInputView,
  AccessRightsView,
  PartyView,
} from "@sayla/ui/components/integrations/access-review-types"
import { PageHead } from "@/components/list"

/** Access review (WF-19): people holding rights that must not go together, across every ERP. */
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
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <AccessReviewScreen s={s} t={t} locale={locale} />
    </>
  )
}
