"use client"

import * as React from "react"
import { useLocale, useTranslations } from "next-intl"

import { useGroupCustomersScreen } from "@sayla/api-client/customer-view"
import { useGroupArScreen } from "@sayla/api-client/group-receivables"
import { GroupCustomersScreen } from "@sayla/ui/components/integrations/customer-view"
import type { PartyView } from "@sayla/ui/components/integrations/customer-view-types"
import { GroupArScreen } from "@sayla/ui/components/integrations/group-receivables"
import type { GroupArRunView } from "@sayla/ui/components/integrations/group-receivables-types"
import { PageHead } from "@/components/list"

/** Group receivables (WF-20): payments that probably belong to another entity, and statements. */
export default function GroupReceivablesPage() {
  const t = useTranslations("groupReceivables")
  const list = useTranslations("customerView")
  const locale = useLocale()
  const [q, setQ] = React.useState("")
  const run = useGroupArScreen<GroupArRunView>()
  const customers = useGroupCustomersScreen<PartyView>(q.trim())
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <div className="flex flex-col gap-6">
        <GroupArScreen s={run} t={t} locale={locale} />
        <section className="flex flex-col gap-3" aria-label={t("customers")}>
          <h2 className="text-lg font-semibold">{t("customers")}</h2>
          <GroupCustomersScreen
            s={customers}
            t={list}
            q={q}
            setQ={setQ}
            href={(id) => `/finance/group-receivables/${id}`}
          />
        </section>
      </div>
    </>
  )
}
