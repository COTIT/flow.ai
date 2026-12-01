"use client"

import { useLocale, useTranslations } from "next-intl"

import {
  useApprovalRequest,
  useDecide,
  usePurchaseApprovals,
} from "@verzo/api-client/business-approvals"
import {
  useRunMove,
  useWorkflowRun,
  useWorkflowRuns,
} from "@verzo/api-client/orchestration"
import { ApprovalsScreen } from "@verzo/ui/components/business-approvals/approvals-screen"
import type {
  ApprovalRequestView,
  ExecutionView,
} from "@verzo/ui/components/business-approvals/types"
import {
  WaitingRuns,
  WaitingStep,
  WorkflowApproval,
} from "@verzo/ui/components/integrations/workflows"
import type {
  Translate,
  WorkflowRunView,
} from "@verzo/ui/components/integrations/workflows-types"
import { Skeleton } from "@verzo/ui/components/skeleton"

/** A workflow approval (WF-07): four eyes and fingerprint stay with the API. */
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

/** One waiting run: loads its steps, then shows the waiting step's single action. */
function Waiting({
  id,
  t,
  locale,
}: {
  id: string
  t: Translate
  locale: string
}) {
  const run = useWorkflowRun<WorkflowRunView>(id)
  const move = useRunMove<WorkflowRunView>()
  const r = run.data?.data
  if (!r) return <Skeleton className="h-24" />
  return (
    <WaitingStep
      t={t}
      locale={locale}
      run={r}
      busy={move.isPending}
      done={move.isSuccess}
      error={move.error}
      approval={(req) => <Approval id={req} t={t} />}
      onDone={(reason) => move.mutate({ run: id, move: "resume", reason })}
    />
  )
}

/** Workflow steps that wait on a person (WF-07), below the purchase approvals. */
function WorkflowSteps() {
  const t = useTranslations("workflows07")
  const locale = useLocale()
  const runs = useWorkflowRuns<WorkflowRunView>({
    status: "waiting_approval,waiting_handoff",
  })
  return (
    <WaitingRuns
      t={t}
      runs={runs}
      card={(r) => <Waiting id={r.id} t={t} locale={locale} />}
    />
  )
}

/**
 * Odoo purchase requests to decide, in Flow (WF-01). Not the agent-task approval scene
 * (components/task/approval-scene.tsx), which stays separate. Mapping fixes live in Office.
 */
export function PurchaseApprovals({ office }: { office: string | null }) {
  const t = useTranslations("businessApprovals")
  const locale = useLocale()
  const s = usePurchaseApprovals<ApprovalRequestView, ExecutionView>()
  return (
    <section className="mx-auto flex w-full max-w-5xl flex-col gap-5 p-1 pb-8">
      <div className="flex flex-col gap-1">
        <h1 className="text-2xl font-semibold tracking-tight">
          {t("list.title")}
        </h1>
        <p className="text-sm text-muted-foreground">{t("list.intro")}</p>
      </div>
      <ApprovalsScreen
        s={s}
        t={t}
        locale={locale}
        mappingHref={(b) =>
          office && b.code === "unmapped" && s.request
            ? `${office}/settings/integrations/${s.request.pair_id}/mappings?entity=${b.entity ?? ""}`
            : undefined
        }
      />
      <WorkflowSteps />
    </section>
  )
}
