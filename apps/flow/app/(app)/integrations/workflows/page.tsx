"use client"

import Link from "next/link"
import { useLocale, useTranslations } from "next-intl"

import {
  useApprovalRequest,
  useDecide,
} from "@verzo/api-client/business-approvals"
import {
  useWorkflowRuns,
  useWorkflowsScreen,
} from "@verzo/api-client/orchestration"
import type { ApprovalRequestView } from "@verzo/ui/components/business-approvals/types"
import { buttonVariants } from "@verzo/ui/components/button"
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
import { WorkflowPage } from "@/components/workflows/workflow-page"
import { HubLink, NeedsYou } from "@/components/workflows/screen-extras"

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

/** Order-to-fulfilment workflows (WF-07) in Flow: steps, checks, test run, publish, runs. */
export default function WorkflowsPage() {
  const t = useTranslations("workflows07")
  const locale = useLocale()
  const s = useWorkflowsScreen<
    WorkflowDefinitionView,
    WorkflowDefinitionView,
    TestRunView,
    WorkflowRunView
  >()
  // Same filter as Flow's approvals page, which shows these steps with one action each.
  const waiting = useWorkflowRuns<WorkflowRunView>({
    status: "waiting_approval,waiting_handoff",
  }).data?.meta.total
  return (
    <WorkflowPage title={t("title")} intro={t("intro")}>
      <HubLink label={t("flowPage.back")} />
      <NeedsYou
        lead={t("flowPage.lead")}
        none={t("flowPage.none")}
        items={
          waiting === undefined
            ? null
            : waiting
              ? [t("flowPage.waiting", { n: waiting })]
              : []
        }
        action={
          <Link
            href="/approvals/purchases"
            className={buttonVariants({
              variant: "outline",
              size: "sm",
              className: "min-h-11",
            })}
          >
            {t("flowPage.openApprovals")}
          </Link>
        }
      />
      <WorkflowsScreen
        s={s}
        t={t}
        locale={locale}
        approval={(id) => <Approval id={id} t={t} />}
      />
    </WorkflowPage>
  )
}
