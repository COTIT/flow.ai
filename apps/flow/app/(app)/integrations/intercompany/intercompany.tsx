"use client"

import { useLocale, useTranslations } from "next-intl"

import { useIntercompanyScreen } from "@verzo/api-client/intercompany"
import { IntercompanyScreen } from "@verzo/ui/components/integrations/intercompany"
import type {
  EntityView,
  IcReconRunView,
  IcReconSummaryView,
} from "@verzo/ui/components/integrations/intercompany-types"
import { WorkflowPage } from "@/components/workflows/workflow-page"

/** Intercompany reconciliation (WF-09) in Flow; group entities are set up in Office. */
export function Intercompany({ office }: { office: string | null }) {
  const t = useTranslations("intercompany")
  const locale = useLocale()
  const s = useIntercompanyScreen<
    EntityView,
    IcReconSummaryView,
    IcReconRunView
  >()
  return (
    <WorkflowPage title={t("title")} intro={t("intro")} say={t("say")}>
      <IntercompanyScreen
        s={s}
        t={t}
        locale={locale}
        setupHref={office && `${office}/settings/integrations/entities`}
      />
    </WorkflowPage>
  )
}
