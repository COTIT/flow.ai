"use client"

import { useLocale, useTranslations } from "next-intl"

import { useIntercompanyScreen } from "@verzo/api-client/intercompany"
import { IntercompanyScreen } from "@verzo/ui/components/integrations/intercompany"
import type {
  EntityView,
  IcReconRunView,
  IcReconSummaryView,
} from "@verzo/ui/components/integrations/intercompany-types"
import { PageHead } from "@/components/list"

/** Intercompany reconciliation (WF-09): do two entities agree on what they owe each other? */
export default function IntercompanyPage() {
  const t = useTranslations("intercompany")
  const locale = useLocale()
  const s = useIntercompanyScreen<
    EntityView,
    IcReconSummaryView,
    IcReconRunView
  >()
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <IntercompanyScreen s={s} t={t} locale={locale} />
    </>
  )
}
