"use client"

import * as React from "react"
import { useLocale, useTranslations } from "next-intl"

import { useGroupStatementScreen } from "@verzo/api-client/group-receivables"
import { GroupStatementScreen } from "@verzo/ui/components/integrations/group-receivables"
import type {
  GroupArRunView,
  GroupArStatementView,
} from "@verzo/ui/components/integrations/group-receivables-types"
import { PageHead } from "@/components/list"

/** One group customer's statement (WF-20): open invoices of every entity, aged per currency. */
export default function GroupStatementPage({
  params,
}: {
  params: Promise<{ party: string }>
}) {
  const { party } = React.use(params)
  const t = useTranslations("groupReceivables")
  const locale = useLocale()
  const s = useGroupStatementScreen<GroupArStatementView, GroupArRunView>(party)
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <GroupStatementScreen s={s} t={t} locale={locale} />
    </>
  )
}
