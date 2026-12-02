"use client"

import { useLocale, useTranslations } from "next-intl"

import { useInTransitScreen } from "@verzo/api-client/in-transit"
import { InTransitScreen } from "@verzo/ui/components/integrations/in-transit"
import type {
  EntityView,
  InTransitRuleView,
  InTransitRunView,
  InTransitSummaryView,
} from "@verzo/ui/components/integrations/in-transit-types"
import { PageHead } from "@/components/list"

/** In transit (WF-10): stock shipped by one group entity and not yet booked in by the other. */
export default function InTransitPage() {
  const t = useTranslations("inTransit")
  const locale = useLocale()
  const s = useInTransitScreen<
    EntityView,
    InTransitRuleView,
    InTransitSummaryView,
    InTransitRunView
  >()
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <InTransitScreen s={s} t={t} locale={locale} />
    </>
  )
}
