"use client"

import { useLocale, useTranslations } from "next-intl"

import { useIntegrationList } from "@sayla/api-client/business-approvals"
import { useDispatchScreen } from "@sayla/api-client/dispatch"
import type { PairView } from "@sayla/ui/components/business-approvals/types"
import { DispatchScreen } from "@sayla/ui/components/integrations/dispatch"
import type {
  DispatchDetailView,
  DispatchPlanView,
} from "@sayla/ui/components/integrations/dispatch-types"
import { WorkflowPage } from "@/components/workflows/workflow-page"

/** Order dispatch (WF-08): can this order ship today? Check, choose, approve elsewhere. */
export default function DispatchPage() {
  const t = useTranslations("dispatch")
  const locale = useLocale()
  const s = useDispatchScreen<DispatchPlanView, DispatchDetailView>()
  const pairs = useIntegrationList<PairView>("pairs")
  const options = (pairs.data?.data ?? [])
    .filter((p) => p.workflow_key === "wf08_dispatch" && p.status === "active")
    .map((p, i) => ({ id: p.id, label: `${t("pair")} ${i + 1}` }))
  return (
    <WorkflowPage title={t("title")} intro={t("intro")} say={t("say")}>
      <DispatchScreen s={s} t={t} locale={locale} pairs={options} />
    </WorkflowPage>
  )
}
