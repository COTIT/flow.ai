"use client"

import { useLocale, useTranslations } from "next-intl"

import { useIcOrdersScreen } from "@verzo/api-client/ic-orders"
import { useGroupEntities } from "@verzo/api-client/intercompany"
import { IcBillsScreen } from "@verzo/ui/components/integrations/ic-bills"
import type {
  IcProposalView,
  IcStatus,
} from "@verzo/ui/components/integrations/ic-bills-types"
import { WorkflowPage } from "@/components/workflows/workflow-page"

/** Intercompany orders (WF-16): a buyer's confirmed purchase order proposes one draft sales order in the seller entity. */
export default function IcOrdersPage() {
  const t = useTranslations("icOrders")
  const tx = useTranslations("businessApprovals")
  const locale = useLocale()
  const s = useIcOrdersScreen<IcProposalView>()
  const entities = useGroupEntities<{ id: string; legal_name: string }>()
  const names = new Map(
    (entities.data?.data ?? []).map((e) => [e.id, e.legal_name])
  )
  return (
    <WorkflowPage title={t("title")} intro={t("intro")} say={t("say")}>
      <IcBillsScreen
        s={{
          ...s,
          status: s.status as IcStatus | null,
          setStatus: (v) => s.setStatus(v),
        }}
        t={t}
        tx={tx}
        locale={locale}
        entity={(id) => names.get(id) ?? t("unknownEntity")}
        handOffErps={["office"]}
        testId="ic-order"
      />
    </WorkflowPage>
  )
}
