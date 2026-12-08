"use client"

import * as React from "react"
import { useLocale, useTranslations } from "next-intl"

import { useCreditExposureScreen } from "@verzo/api-client/credit-exposure"
import { CreditExposureScreen } from "@verzo/ui/components/integrations/credit-exposure"
import type {
  CreditExposureView,
  CreditLimitView,
  PartyView,
} from "@verzo/ui/components/integrations/credit-exposure-types"
import { WorkflowPage } from "@/components/workflows/workflow-page"

/** One group customer (WF-17) in Flow: its group credit limit and open exposure in every ERP. */
export default function CreditExposurePage({
  params,
}: {
  params: Promise<{ party: string }>
}) {
  const { party } = React.use(params)
  const t = useTranslations("creditExposure")
  const locale = useLocale()
  const s = useCreditExposureScreen<
    PartyView,
    CreditLimitView,
    CreditExposureView
  >(party)
  return (
    <WorkflowPage title={t("title")} intro={t("intro")} say={t("say")}>
      <CreditExposureScreen s={s} t={t} locale={locale} />
    </WorkflowPage>
  )
}
