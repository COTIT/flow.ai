"use client"

import { useLocale, useTranslations } from "next-intl"

import { useReplenishmentScreen } from "@verzo/api-client/replenishment"
import { ReplenishmentScreen } from "@verzo/ui/components/integrations/replenishment"
import type {
  ProposalStatus,
  ReplenishProposalView,
} from "@verzo/ui/components/integrations/replenishment-types"
import { PageHead } from "@/components/list"

/** Low-stock replenishment: proposals from Odoo reorder rules, approval before ordering (WF-06). */
export default function ReplenishmentPage() {
  const t = useTranslations("replenishment")
  const tx = useTranslations("businessApprovals")
  const locale = useLocale()
  const s = useReplenishmentScreen<ReplenishProposalView>()
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <ReplenishmentScreen
        s={{
          ...s,
          status: s.status as ProposalStatus | null,
          setStatus: (v) => s.setStatus(v),
        }}
        t={t}
        tx={tx}
        locale={locale}
        approvalsHref="/approvals/purchases"
      />
    </>
  )
}
