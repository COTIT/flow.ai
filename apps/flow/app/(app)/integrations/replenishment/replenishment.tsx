"use client"

import { useLocale, useTranslations } from "next-intl"

import { useIntegrationList } from "@verzo/api-client/business-approvals"
import { useReplenishmentScreen } from "@verzo/api-client/replenishment"
import type { ConnectionView } from "@verzo/ui/components/business-approvals/types"
import { ReplenishmentScreen } from "@verzo/ui/components/integrations/replenishment"
import type {
  ProposalStatus,
  ReplenishProposalView,
} from "@verzo/ui/components/integrations/replenishment-types"
import { WorkflowPage } from "@/components/workflows/workflow-page"

/**
 * Low-stock replenishment: proposals from Odoo reorder rules, approval before ordering (WF-06).
 * A new Sayla Office purchase order is made in Office, so that link goes to the Office origin.
 */
export function Replenishment({ office }: { office: string | null }) {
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
        newPurchaseHref={office ? `${office}/purchases/new` : undefined}
      />
    </WorkflowPage>
  )
}
