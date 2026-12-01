"use client"

import * as React from "react"
import { useTranslations } from "next-intl"

import { useGroupCustomersScreen } from "@verzo/api-client/customer-view"
import { GroupCustomersScreen } from "@verzo/ui/components/integrations/customer-view"
import type { PartyView } from "@verzo/ui/components/integrations/customer-view-types"
import { PageHead } from "@/components/list"

/** Group customers (WF-11): one customer, its records in every ERP of the group. */
export default function GroupCustomersPage() {
  const t = useTranslations("customerView")
  const [q, setQ] = React.useState("")
  const s = useGroupCustomersScreen<PartyView>(q.trim())
  return (
    <>
      <PageHead title={t("list.title")} description={t("list.intro")} />
      <GroupCustomersScreen
        s={s}
        t={t}
        q={q}
        setQ={setQ}
        href={(id) => `/customers/group/${id}`}
      />
    </>
  )
}
