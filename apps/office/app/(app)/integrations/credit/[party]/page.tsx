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
import { PageHead } from "@/components/list"

/** One group customer (WF-17): its group credit limit and open exposure in every ERP. */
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
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <CreditExposureScreen s={s} t={t} locale={locale} />
    </>
  )
}
