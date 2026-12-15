"use client"

import { useLocale, useTranslations } from "next-intl"

import { useIntegrationList } from "@sayla/api-client/business-approvals"
import { useReplenishmentScreen } from "@sayla/api-client/replenishment"
import type { ConnectionView } from "@sayla/ui/components/business-approvals/types"
import { ReplenishmentScreen } from "@sayla/ui/components/integrations/replenishment"
import type {
  ProposalStatus,
  ReplenishProposalView,
} from "@sayla/ui/components/integrations/replenishment-types"
import { WorkflowPage } from "@/components/workflows/workflow-page"

export default function Replenishment() {
  const t = useTranslations("replenishment")
  const tx = useTranslations("businessApprovals")
  const locale = useLocale()
  const s = useReplenishmentScreen<ReplenishProposalView>()
  const connections = useIntegrationList<ConnectionView>("connections")
  const officeSources = (connections.data?.data ?? [])
    .filter((c) => c.provider === "office")
    .map((c) => c.id)
  return (
    <WorkflowPage title={t("title")} intro={t("intro")} say={t("say")}>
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
        officeSources={officeSources}
        newPurchaseHref="/purchases/new"
      />
    </WorkflowPage>
  )
}
