"use client"

import { useLocale, useTranslations } from "next-intl"

import { useBankChangesScreen } from "@verzo/api-client/bank-changes"
import { BankChangesScreen } from "@verzo/ui/components/integrations/bank-changes"
import type {
  BankCaseView,
  BankEntityView,
} from "@verzo/ui/components/integrations/bank-changes-types"
import { WorkflowPage } from "@/components/workflows/workflow-page"

/**
 * Bank detail changes (WF-18) in Flow: a vendor's bank account changed in an ERP; call back first.
 * No voice hint: the assistant cannot record a call-back.
 */
export default function BankChangesPage() {
  const t = useTranslations("bankChanges")
  const locale = useLocale()
  const s = useBankChangesScreen<BankCaseView, BankEntityView>()
  return (
    <WorkflowPage title={t("title")} intro={t("intro")}>
      <BankChangesScreen s={s} t={t} locale={locale} />
    </WorkflowPage>
  )
}
