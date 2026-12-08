"use client"

import { useLocale, useTranslations } from "next-intl"

import { useIcBillsScreen } from "@verzo/api-client/ic-bills"
import { useGroupEntities } from "@verzo/api-client/intercompany"
import { IcBillsScreen } from "@verzo/ui/components/integrations/ic-bills"
import type {
  IcProposalView,
  IcStatus,
} from "@verzo/ui/components/integrations/ic-bills-types"
import { WorkflowPage } from "@/components/workflows/workflow-page"

/** Intercompany bills (WF-13) in Flow: a posted IC invoice proposes one draft bill in the other entity. */
export default function IcBillsPage() {
  const t = useTranslations("icBills")
  const tx = useTranslations("businessApprovals")
  const locale = useLocale()
  const s = useIcBillsScreen<IcProposalView>()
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
      />
    </WorkflowPage>
  )
}
