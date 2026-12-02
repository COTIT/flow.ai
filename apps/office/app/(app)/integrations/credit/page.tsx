"use client"

import * as React from "react"
import { useTranslations } from "next-intl"

import { useGroupCustomersScreen } from "@verzo/api-client/customer-view"
import { GroupCustomersScreen } from "@verzo/ui/components/integrations/customer-view"
import type { PartyView } from "@verzo/ui/components/integrations/customer-view-types"
import { PageHead } from "@/components/list"

/** Group credit (WF-17): pick a group customer to set its limit and check its exposure. */
export default function GroupCreditPage() {
  const t = useTranslations("creditExposure")
  const list = useTranslations("customerView")
  const [q, setQ] = React.useState("")
  const s = useGroupCustomersScreen<PartyView>(q.trim())
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <GroupCustomersScreen
        s={s}
        t={list}
        q={q}
        setQ={setQ}
        href={(id) => `/integrations/credit/${id}`}
      />
    </>
  )
}
