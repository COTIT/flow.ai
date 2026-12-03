"use client"

import { useLocale, useTranslations } from "next-intl"

import { useBankChangesScreen } from "@verzo/api-client/bank-changes"
import { BankChangesScreen } from "@verzo/ui/components/integrations/bank-changes"
import type {
  BankCaseView,
  BankEntityView,
} from "@verzo/ui/components/integrations/bank-changes-types"
import { PageHead } from "@/components/list"

/** Bank detail changes (WF-18): a vendor's bank account changed in an ERP; call back first. */
export default function BankChangesPage() {
  const t = useTranslations("bankChanges")
  const locale = useLocale()
  const s = useBankChangesScreen<BankCaseView, BankEntityView>()
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <BankChangesScreen s={s} t={t} locale={locale} />
    </>
  )
}
