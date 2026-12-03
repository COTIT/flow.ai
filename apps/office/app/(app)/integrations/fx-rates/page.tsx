"use client"

import { useLocale, useTranslations } from "next-intl"

import { useFxRatesScreen } from "@verzo/api-client/fx-rates"
import { FxRatesScreen } from "@verzo/ui/components/integrations/fx-rates"
import type {
  FxRatesRunView,
  FxRatesSummaryView,
  FxTolerancesInputView,
  FxToleranceView,
} from "@verzo/ui/components/integrations/fx-rates-types"
import { PageHead } from "@/components/list"

/** Exchange rates (WF-21): does every ERP of the group use the same rate per pair and date? */
export default function FxRatesPage() {
  const t = useTranslations("fxRates")
  const locale = useLocale()
  const s = useFxRatesScreen<
    FxToleranceView,
    FxTolerancesInputView,
    FxRatesSummaryView,
    FxRatesRunView
  >()
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <FxRatesScreen s={s} t={t} locale={locale} />
    </>
  )
}
