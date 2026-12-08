"use client"

import Link from "next/link"
import { useTranslations } from "next-intl"

import { useSession } from "@verzo/api-client/auth"
import { useApprovalsRequestsList } from "@verzo/api-client/endpoints/approvals"
import { useReviewCasesList } from "@verzo/api-client/endpoints/review-cases"
import {
  useWorkflowsIncidentsList,
  useWorkflowsRunsList,
} from "@verzo/api-client/endpoints/workflows"
import { useRights } from "@verzo/api-client/rights"
import { EmptyState } from "@verzo/ui/components/empty-state"
import { Notice } from "@verzo/ui/components/notice"
import { Skeleton } from "@verzo/ui/components/skeleton"
import { FLOW_CAPABILITIES } from "@verzo/voice/lib/capabilities"
import { hubSections, waitingByScreen } from "@/lib/workflow-hub"
import { WorkflowPage } from "./workflow-page"

type Waiting = {
  kind: "cases" | "approvals" | "incidents" | "waiting"
  n: number
}

const HREF = new Map(
  FLOW_CAPABILITIES.flatMap((c) =>
    "href" in c.entry ? [[c.id, c.entry.href] as const] : []
  )
)

/** What waits on the person, per tile, from existing lists only; undefined while unknown. */
function useWaiting(enabled: boolean, view: boolean) {
  const ws = useSession((s) => s.workspaceId) ?? ""
  const on = (allowed: boolean) => ({
    query: { enabled: Boolean(ws) && allowed, retry: false },
  })
  // shortcut: one page of 200 open cases; past that a tile under-counts. Page it when cases grow.
  const cases = useReviewCasesList(
    ws,
    { status: "open", page_size: "200" },
    on(enabled && view)
  )
  const approvals = useApprovalsRequestsList(
    ws,
    { scope: "decidable", status: "pending", page_size: "1" },
    on(enabled)
  )
  const incidents = useWorkflowsIncidentsList(
    ws,
    { status: "open", page_size: "1" },
    on(enabled && view)
  )
  const runs = useWorkflowsRunsList(
    ws,
    { status: "waiting_approval,waiting_handoff", page_size: "1" },
    on(enabled && view)
  )
  const byScreen = cases.data ? waitingByScreen(cases.data.data) : undefined
  const total = (q: { data?: { meta: { total: number } } }) =>
    q.data?.meta.total
  const of = (id: string): Waiting | undefined => {
    if (id === "purchase_approvals") {
      const n = total(approvals)
      return n === undefined ? undefined : { kind: "approvals", n }
    }
    if (id === "sync_incidents") {
      const n = total(incidents)
      return n === undefined ? undefined : { kind: "incidents", n }
    }
    if (id === "custom_workflows") {
      const n = total(runs)
      return n === undefined ? undefined : { kind: "waiting", n }
    }
    return byScreen ? { kind: "cases", n: byScreen[id] ?? 0 } : undefined
  }
  const failed = [cases, approvals, incidents, runs].some((q) => q.isError)
  return { of, failed }
}

function Tile({ id, waiting }: { id: string; waiting?: Waiting }) {
  const t = useTranslations("flowWorkflows")
  const d = useTranslations("discovery.capabilities")
  const busy = Boolean(waiting?.n)
  return (
    <li className="min-w-0">
      <Link
        href={HREF.get(id)!}
        prefetch={false}
        data-waiting={busy || undefined}
        className="flex h-full min-h-11 flex-col gap-1.5 rounded-2xl border border-(--hair) bg-card/60 p-4 transition-colors duration-150 hover:bg-card focus-visible:outline-2 focus-visible:outline-(--gold) data-waiting:border-(--gold)/60"
      >
        <span className="font-semibold text-balance">{d(`${id}.label`)}</span>
        <span className="text-sm text-pretty text-muted-foreground">
          {d(`${id}.description`)}
        </span>
        {waiting ? (
          <span
            className={`mt-auto flex items-center gap-2 pt-1 text-sm tabular-nums ${busy ? "font-medium" : "text-muted-foreground"}`}
          >
            {busy ? (
              <span aria-hidden className="size-2 rounded-full bg-(--gold)" />
            ) : null}
            {busy
              ? t(`needs.${waiting.kind}`, { count: waiting.n })
              : t("needs.none")}
          </span>
        ) : null}
      </Link>
    </li>
  )
}

/**
 * "Group workflows": every workflow screen this role may use, grouped, each saying what waits
 * on the person now. One tap opens the screen; nothing is decided here.
 */
export function WorkflowsHub() {
  const t = useTranslations("flowWorkflows")
  const { read, may } = useRights()
  const sections = read ? hubSections(may) : []
  const waiting = useWaiting(read, read && may("integration.view"))
  return (
    <WorkflowPage title={t("title")} intro={t("intro")}>
      {waiting.failed ? <Notice variant="warning" title={t("error")} /> : null}
      {!read ? (
        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
          {Array.from({ length: 6 }, (_, i) => (
            <Skeleton key={i} className="h-28 rounded-2xl" />
          ))}
        </div>
      ) : sections.length ? (
        sections.map((s) => (
          <section
            key={s.id}
            aria-labelledby={`hub-${s.id}`}
            className="flex flex-col gap-3"
          >
            <h2 id={`hub-${s.id}`} className="text-lg font-semibold">
              {t(`sections.${s.id}`)}
            </h2>
            <ul className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
              {s.caps.map((id) => (
                <Tile key={id} id={id} waiting={waiting.of(id)} />
              ))}
            </ul>
          </section>
        ))
      ) : (
        <EmptyState title={t("empty.title")} description={t("empty.text")} />
      )}
    </WorkflowPage>
  )
}
