"use client"

import { useLocale, useTranslations } from "next-intl"

import {
  useApprovalRequest,
  useDecide,
} from "@verzo/api-client/business-approvals"
import { useWorkflowsScreen } from "@verzo/api-client/orchestration"
import type { ApprovalRequestView } from "@verzo/ui/components/business-approvals/types"
import {
  WorkflowApproval,
  WorkflowsScreen,
} from "@verzo/ui/components/integrations/workflows"
import type {
  TestRunView,
  Translate,
  WorkflowDefinitionView,
  WorkflowRunView,
} from "@verzo/ui/components/integrations/workflows-types"
import { Skeleton } from "@verzo/ui/components/skeleton"
import { PageHead } from "@/components/list"

/** The approval of a waiting step: four eyes and fingerprint checks stay with the API. */
function Approval({ id, t }: { id: string; t: Translate }) {
  const request = useApprovalRequest<ApprovalRequestView>(id)
  const decide = useDecide<ApprovalRequestView>()
  const r = request.data?.data
  if (!r) return <Skeleton className="h-24" />
  return (
    <WorkflowApproval
      t={t}
      request={r}
      busy={decide.isPending}
      error={decide.error}
      done={decide.isSuccess}
      onDecide={(decision, comment) =>
        decide.mutate({
          id,
          decision,
          fingerprint: r.fingerprint,
          ...(comment.trim() ? { comment: comment.trim() } : {}),
        })
      }
    />
  )
}

/** Order-to-fulfilment workflows: steps, checks, test run, publish, runs (WF-07). */
export default function WorkflowsPage() {
  const t = useTranslations("workflows07")
  const locale = useLocale()
  const s = useWorkflowsScreen<
    WorkflowDefinitionView,
    WorkflowDefinitionView,
    TestRunView,
    WorkflowRunView
  >()
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      <WorkflowsScreen
        s={s}
        t={t}
        locale={locale}
        approval={(id) => <Approval id={id} t={t} />}
      />
    </>
  )
}
