"use client"

import * as React from "react"
import { useLocale, useTranslations } from "next-intl"

import { useCustomerViewScreen } from "@verzo/api-client/customer-view"
import { CustomerViewScreen } from "@verzo/ui/components/integrations/customer-view"
import type {
  CustomerViewRunView,
  CustomerViewSummaryView,
  PartyView,
} from "@verzo/ui/components/integrations/customer-view-types"
import { PageHead } from "@/components/list"

/** One group customer (WF-11): what we shipped and billed to it across every ERP. */
export default function CustomerViewPage({
  params,
}: {
  params: Promise<{ party: string }>
}) {
  const { party } = React.use(params)
  const t = useTranslations("customerView")
  const locale = useLocale()
  const s = useCustomerViewScreen<
    PartyView,
    CustomerViewSummaryView,
    CustomerViewRunView
  >(party)
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <CustomerViewScreen s={s} t={t} locale={locale} />
    </>
  )
}
