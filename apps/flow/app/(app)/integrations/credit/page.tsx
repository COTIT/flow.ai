"use client"

import * as React from "react"
import { useTranslations } from "next-intl"

import { useGroupCustomersScreen } from "@verzo/api-client/customer-view"
import { GroupCustomersScreen } from "@verzo/ui/components/integrations/customer-view"
import type { PartyView } from "@verzo/ui/components/integrations/customer-view-types"
import { WorkflowPage } from "@/components/workflows/workflow-page"

/** Group credit (WF-17) in Flow: pick a group customer to set its limit and check its exposure. */
export default function GroupCreditPage() {
  const t = useTranslations("creditExposure")
  const list = useTranslations("customerView")
  const [q, setQ] = React.useState("")
  const s = useGroupCustomersScreen<PartyView>(q.trim())
  return (
    <WorkflowPage title={t("title")} intro={t("intro")} say={t("say")}>
      <GroupCustomersScreen
        s={s}
        t={list}
        q={q}
        setQ={setQ}
        href={(id) => `/integrations/credit/${id}`}
      />
    </WorkflowPage>
  )
}
