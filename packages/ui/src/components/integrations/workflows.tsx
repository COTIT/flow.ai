"use client"

import * as React from "react"
import { ArrowLeft } from "lucide-react"

import { Badge } from "../badge"
import { Button } from "../button"
import { EmptyState } from "../empty-state"
import { Label } from "../label"
import { Notice } from "../notice"
import { Pager } from "../pager"
import { Skeleton } from "../skeleton"
import { Textarea } from "../textarea"
import type {
  RunStepView,
  SpecStepView,
  TestRunView,
  Translate,
  WorkflowDefinitionView,
  WorkflowRunView,
  WorkflowVersionView,
} from "./workflows-types"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
}

/** A code as text from `workflows07.<group>.<code>`; unknown codes read as `unknown`. */
function word(t: Translate, group: string, code: string) {
  const key = `${group}.${code}`
  return t.has && !t.has(key) ? t(`${group}.unknown`) : t(key)
}

/** API failure as a sentence; raw codes never reach the screen. */
export function workflowsErrorText(t: Translate, error: unknown) {
  const r = (
    error as {
      response?: {
        status?: number
        data?: { message?: string; code?: string }
      }
    } | null
  )?.response
  const code = r?.data?.code
  for (const c of [
    "four_eyes_required",
    "version_already_published",
    "definition_invalid",
    "gate_not_passed",
    "run_state_changed",
  ])
    if (code === c) return t(`error.${c}`)
  if (r?.status === 422 && r.data?.message) return r.data.message
  if (r?.status === 404) return t("error.notFound")
  if (r?.status === 403) return t("error.forbidden")
  return t("error.unknown")
}

function tone(
  status: string
): "default" | "secondary" | "destructive" | "outline" {
  if (["failed", "cancelled", "retired"].includes(status)) return "destructive"
  if (["succeeded", "published", "done"].includes(status)) return "secondary"
  return "outline"
}

function useWhen(locale: string) {
  return (iso: string) =>
    new Intl.DateTimeFormat(locale, {
      dateStyle: "medium",
      timeStyle: "short",
    }).format(new Date(iso))
}

/** A version's steps: who owns each one, whether it changes data, and its live check. */
export function WorkflowSteps({
  t,
  version,
}: {
  t: Translate
  version: WorkflowVersionView
}) {
  const steps = (version.spec.steps ?? []) as SpecStepView[]
  const info = new Map(version.validation.steps.map((s) => [s.step, s]))
  return (
    <ol className="flex flex-col gap-2" data-testid="workflow-steps">
      {steps.map((s, i) => {
        const v = info.get(s.key)
        return (
          <li
            key={`${s.key}-${i}`}
            className="flex flex-col gap-1 rounded-lg border p-3"
            data-testid="workflow-step"
          >
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-sm text-muted-foreground tabular-nums">
                {i + 1}.
              </span>
              <span className="min-w-0 font-medium break-words">
                {word(t, "library", s.library ?? s.kind)}
              </span>
              {v ? (
                <Badge variant="outline">
                  {word(t, "system", v.owner_system)}
                </Badge>
              ) : null}
              {v?.dangerous ? (
                <Badge variant="destructive">{t("changesData")}</Badge>
              ) : null}
              {v?.gate ? (
                <Badge variant={v.gate_passed ? "secondary" : "outline"}>
                  {v.gate_passed ? t("gatePassed") : t("gateOpen")}
                </Badge>
              ) : null}
            </div>
            {s.instructions ? (
              <p className="text-sm break-words">{s.instructions}</p>
            ) : null}
            {s.condition ? (
              <p className="text-xs break-words text-muted-foreground">
                {t("onlyIf", {
                  left: s.condition.left,
                  op: word(t, "op", s.condition.op),
                  right: s.condition.right ?? "",
                })}
              </p>
            ) : null}
          </li>
        )
      })}
    </ol>
  )
}

/** One step of a run: status, what it read or decided, deadline, and its action slot. */
function RunStepItem({
  t,
  locale,
  step,
  children,
}: {
  t: Translate
  locale: string
  step: RunStepView
  children?: React.ReactNode
}) {
  const when = useWhen(locale)
  const out = step.output ?? {}
  const text = (k: string) =>
    typeof out[k] === "string" ? (out[k] as string) : null
  return (
    <li
      className="flex flex-col gap-2 rounded-lg border p-3"
      data-testid="run-step"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        {/* The step's own name, as its author typed it. */}
        <span className="min-w-0 font-medium break-words" data-raw>
          {step.step_key}
        </span>
        <Badge variant={tone(step.status)}>
          {word(t, "stepStatus", step.status)}
        </Badge>
      </div>
      {text("name") || text("amount") ? (
        <p className="text-sm">
          {t("order", {
            name: text("name") ?? "–",
            amount: text("amount") ?? "–",
            currency: text("currency") ?? "",
          })}
        </p>
      ) : null}
      {text("done_deliveries") ? (
        <p className="text-sm">
          {t("deliveries", { count: text("done_deliveries")! })}
        </p>
      ) : null}
      {text("instructions") ? (
        <p className="text-sm break-words">{text("instructions")}</p>
      ) : null}
      {step.due_at ? (
        <p className="text-xs text-muted-foreground">
          {t("due", { when: when(step.due_at) })}
        </p>
      ) : null}
      {text("replenishment") ? (
        <p className="text-sm">{t("replenishmentQueued")}</p>
      ) : null}
      {step.execution ? (
        <p className="text-xs text-muted-foreground">
          {word(t, "execution", step.execution.status)}
          {step.execution.status === "cancelled" && step.execution.reason
            ? ` · ${word(t, "executionReason", step.execution.reason)}`
            : ""}
        </p>
      ) : null}
      <p className="text-xs text-muted-foreground">
        {t("updated", { when: when(step.updated_at) })}
      </p>
      {children}
    </li>
  )
}

/** Reason box with one primary action (resume or cancel). */
function ReasonAction({
  t,
  id,
  label,
  busy,
  variant,
  onSubmit,
}: {
  t: Translate
  id: string
  label: string
  busy: boolean
  variant?: "outline"
  onSubmit(reason: string): void
}) {
  const [reason, setReason] = React.useState("")
  return (
    <form
      className="flex flex-col gap-2"
      onSubmit={(e) => {
        e.preventDefault()
        onSubmit(reason)
      }}
    >
      <Label htmlFor={id}>{t("reasonLabel")}</Label>
      <Textarea
        id={id}
        value={reason}
        maxLength={2000}
        onChange={(e) => setReason(e.target.value)}
      />
      <Button
        type="submit"
        size="lg"
        variant={variant}
        className="min-h-11 self-start"
        disabled={busy || !reason.trim()}
      >
        {label}
      </Button>
    </form>
  )
}

/** A run's step timeline with the action its state allows. */
export function RunTimeline({
  t,
  locale,
  run,
  busy,
  approval,
  onMove,
}: {
  t: Translate
  locale: string
  run: WorkflowRunView
  busy: boolean
  approval(requestId: string): React.ReactNode
  onMove(move: "resume" | "cancel", reason: string): void
}) {
  const live = !["succeeded", "failed", "cancelled"].includes(run.status)
  const resumable =
    run.status === "waiting_handoff" || run.status === "waiting_data"
  return (
    <div className="flex flex-col gap-3" data-testid="run-timeline">
      <ol className="flex flex-col gap-2">
        {run.steps.map((s) => (
          <RunStepItem key={s.step_no} t={t} locale={locale} step={s}>
            {s.step_no === run.current_step &&
            run.status === "waiting_approval" &&
            s.approval_request_id
              ? approval(s.approval_request_id)
              : null}
            {s.step_no === run.current_step && resumable ? (
              <ReasonAction
                t={t}
                id={`resume-${run.id}`}
                label={
                  run.status === "waiting_data"
                    ? t("confirmDelivered")
                    : t("markDone")
                }
                busy={busy}
                onSubmit={(r) => onMove("resume", r)}
              />
            ) : null}
          </RunStepItem>
        ))}
      </ol>
      {live ? (
        <details className="rounded-lg border p-3">
          <summary className="min-h-11 cursor-pointer py-2 text-sm font-medium">
            {t("cancelRun")}
          </summary>
          <p className="mb-2 text-sm text-muted-foreground">
            {t("cancelHint")}
          </p>
          <ReasonAction
            t={t}
            id={`cancel-${run.id}`}
            label={t("cancelRun")}
            busy={busy}
            variant="outline"
            onSubmit={(r) => onMove("cancel", r)}
          />
        </details>
      ) : null}
    </div>
  )
}

/** Approve or reject a workflow approval step (four eyes and fingerprint are the API's). */
export function WorkflowApproval({
  t,
  request,
  busy,
  error,
  done,
  onDecide,
}: {
  t: Translate
  request: {
    status: string
    can_decide: boolean
    snapshot?: { [key: string]: unknown } | null
    blocked_reasons?: { code: string }[]
  }
  busy: boolean
  error: unknown
  done?: boolean
  onDecide(decision: "approve" | "reject", comment: string): void
}) {
  const [comment, setComment] = React.useState("")
  const wf = (request.snapshot?.wf07 ?? {}) as { instructions?: string | null }
  return (
    <div
      className="flex flex-col gap-2 rounded-md bg-muted/40 p-3"
      data-testid="workflow-approval"
    >
      {wf.instructions ? <p className="text-sm">{wf.instructions}</p> : null}
      {done ? (
        <Notice variant="success" title={t("approvalSaved")} />
      ) : request.status === "blocked" ? (
        <Notice variant="warning" title={t("approvalBlocked")}>
          {t("approvalBlockedHint")}
        </Notice>
      ) : !request.can_decide ? (
        <p className="text-sm text-muted-foreground">{t("approvalOther")}</p>
      ) : (
        <form
          className="flex flex-col gap-2"
          onSubmit={(e) => {
            e.preventDefault()
            onDecide("approve", comment)
          }}
        >
          <Label htmlFor="wf-approval-comment">{t("commentLabel")}</Label>
          <Textarea
            id="wf-approval-comment"
            value={comment}
            maxLength={2000}
            onChange={(e) => setComment(e.target.value)}
          />
          <div className="flex flex-wrap gap-2">
            <Button
              type="submit"
              size="lg"
              className="min-h-11"
              disabled={busy}
            >
              {t("approve")}
            </Button>
            <Button
              type="button"
              size="lg"
              variant="outline"
              className="min-h-11"
              disabled={busy || !comment.trim()}
              onClick={() => onDecide("reject", comment)}
            >
              {t("reject")}
            </Button>
          </div>
        </form>
      )}
      {error ? (
        <Notice variant="error" title={t("decideError")}>
          {workflowsErrorText(t, error)}
        </Notice>
      ) : null}
    </div>
  )
}

function TestResult({ t, r }: { t: Translate; r: TestRunView }) {
  return (
    <div className="flex flex-col gap-2" data-testid="test-result">
      <Notice variant="info" title={t("testDone")}>
        {t("testWrites", { count: r.writes })}
      </Notice>
      <ol className="flex flex-col gap-1 text-sm">
        {r.steps.map((s, i) => (
          <li key={`${s.step}-${i}`} className="break-words">
            <span className="font-medium">{s.step}</span> ·{" "}
            {word(t, "system", s.owner_system)} · {s.outcome}
          </li>
        ))}
      </ol>
    </div>
  )
}

/**
 * Order-to-fulfilment workflows (WF-07) for Office: workflow list beside the detail on wide
 * screens, one at a time on a phone. The API validates, publishes and moves runs; this shows.
 */
export function WorkflowsScreen({
  s,
  t,
  locale,
  approval,
}: {
  s: {
    page: number
    setPage(p: number): void
    list: Query<{
      data: WorkflowDefinitionView[]
      meta?: { last_page?: number }
    }>
    selected: string | null
    select(id: string | null): void
    detail: Query<{ data: WorkflowDefinitionView }>
    runs: Query<{ data: WorkflowRunView[] }>
    run: string | null
    selectRun(id: string | null): void
    runDetail: Query<{ data: WorkflowRunView }>
    test(version: number): void
    testResult: TestRunView | null
    testing: boolean
    publish(version: number): void
    published: boolean
    retire(): void
    retired: boolean
    move(move: "resume" | "cancel", reason: string): void
    moved: "resume" | "cancel" | null
    busy: boolean
    error: unknown
  }
  t: Translate
  locale: string
  approval(requestId: string): React.ReactNode
}) {
  const when = useWhen(locale)
  const items = s.list.data?.data ?? []
  const lastPage = s.list.data?.meta?.last_page ?? 1
  const d = s.detail.data?.data
  const [shown, setShown] = React.useState<number | null>(null)
  const version = d?.versions.find((v) => v.version === shown) ?? d?.versions[0]
  const runs = s.runs.data?.data ?? []
  const run = s.runDetail.data?.data
  const loadError = (q: Query<unknown>) => (
    <Notice
      variant="error"
      title={t("loadError")}
      action={
        <Button variant="outline" size="lg" onClick={() => void q.refetch()}>
          {t("retry")}
        </Button>
      }
    >
      {workflowsErrorText(t, q.error)}
    </Notice>
  )
  return (
    <div className="grid gap-4 md:grid-cols-[minmax(16rem,22rem)_1fr]">
      <section
        aria-label={t("listLabel")}
        className={`flex min-w-0 flex-col gap-3 ${s.selected ? "max-md:hidden" : ""}`}
      >
        {s.list.isPending ? (
          <div className="flex flex-col gap-2">
            <Skeleton className="h-16" />
            <Skeleton className="h-16" />
          </div>
        ) : s.list.isError ? (
          loadError(s.list)
        ) : items.length === 0 ? (
          <EmptyState title={t("empty")} description={t("emptyHint")} />
        ) : (
          <>
            <ul className="flex flex-col gap-2" data-testid="workflow-list">
              {items.map((w) => (
                <li key={w.id}>
                  <button
                    type="button"
                    onClick={() => {
                      setShown(null)
                      s.select(w.id)
                    }}
                    aria-current={s.selected === w.id ? "true" : undefined}
                    className={`flex min-h-11 w-full flex-col gap-1 rounded-lg border p-3 text-left hover:bg-muted/50 ${s.selected === w.id ? "border-primary" : ""}`}
                  >
                    <span className="flex flex-wrap items-center justify-between gap-2">
                      <span className="min-w-0 font-medium break-words">
                        {w.title}
                      </span>
                      <Badge variant={tone(w.status)}>
                        {word(t, "status", w.status)}
                      </Badge>
                    </span>
                    <span className="text-xs text-muted-foreground">
                      {t("versions", { count: w.versions.length })} ·{" "}
                      {when(w.updated_at)}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
            {lastPage > 1 ? (
              <Pager
                page={s.page}
                lastPage={lastPage}
                summary={t("page", { page: s.page, last: lastPage })}
                previous={t("previous")}
                next={t("next")}
                onPage={s.setPage}
              />
            ) : null}
          </>
        )}
      </section>

      <section
        aria-label={t("detailLabel")}
        className={`flex min-w-0 flex-col gap-4 ${s.selected ? "" : "max-md:hidden"}`}
      >
        {!s.selected ? (
          <EmptyState title={t("pick")} description={t("pickHint")} />
        ) : s.detail.isPending ? (
          <Skeleton className="h-64" />
        ) : s.detail.isError || !d || !version ? (
          loadError(s.detail)
        ) : (
          <>
            <Button
              variant="ghost"
              size="lg"
              className="min-h-11 self-start md:hidden"
              onClick={() => s.select(null)}
            >
              <ArrowLeft aria-hidden /> {t("back")}
            </Button>
            <header className="flex flex-col gap-1">
              <h2 className="text-lg font-semibold break-words">{d.title}</h2>
              <p className="text-sm text-muted-foreground">
                {word(t, "status", d.status)} ·{" "}
                {t("author", { name: version.created_by.name })}
                {version.published_by
                  ? ` · ${t("publisher", { name: version.published_by.name })}`
                  : ""}
              </p>
              <p className="text-sm text-muted-foreground">
                {t("verifiedNote")}
              </p>
            </header>
            {d.versions.length > 1 ? (
              <div
                role="group"
                aria-label={t("versionPick")}
                className="flex flex-wrap gap-2"
              >
                {d.versions.map((v) => (
                  <Button
                    key={v.version}
                    size="sm"
                    className="min-h-11 min-w-11"
                    variant={
                      v.version === version.version ? "secondary" : "outline"
                    }
                    aria-pressed={v.version === version.version}
                    onClick={() => setShown(v.version)}
                  >
                    {t("versionN", { n: v.version })}
                  </Button>
                ))}
              </div>
            ) : null}
            {version.validation.ok ? (
              <Notice variant="success" title={t("valid")} />
            ) : (
              <Notice variant="warning" title={t("invalid")}>
                <ul className="list-disc pl-4">
                  {version.validation.errors.map((e, i) => (
                    <li key={i} className="break-words">
                      {e.step === "spec"
                        ? e.message
                        : `${e.step}: ${e.message}`}
                    </li>
                  ))}
                </ul>
              </Notice>
            )}
            <WorkflowSteps t={t} version={version} />
            {s.published ? (
              <Notice variant="success" title={t("publishedDone")} />
            ) : null}
            {s.retired ? (
              <Notice variant="info" title={t("retiredDone")} />
            ) : null}
            {s.error ? (
              <Notice variant="error" title={t("actionError")}>
                {workflowsErrorText(t, s.error)}
              </Notice>
            ) : null}
            <div className="flex flex-wrap gap-2">
              {!version.published_at ? (
                <Button
                  size="lg"
                  className="min-h-11"
                  disabled={s.busy}
                  onClick={() => s.publish(version.version)}
                >
                  {t("publish")}
                </Button>
              ) : null}
              <Button
                size="lg"
                variant="outline"
                className="min-h-11"
                disabled={s.testing}
                onClick={() => s.test(version.version)}
              >
                {t("test")}
              </Button>
              {d.status === "published" ? (
                <Button
                  size="lg"
                  variant="outline"
                  className="min-h-11"
                  disabled={s.busy}
                  onClick={s.retire}
                >
                  {t("retire")}
                </Button>
              ) : null}
            </div>
            {!version.published_at ? (
              <p className="text-xs text-muted-foreground">
                {t("fourEyesHint")}
              </p>
            ) : null}
            {s.testResult ? <TestResult t={t} r={s.testResult} /> : null}

            <section
              aria-label={t("runsLabel")}
              className="flex flex-col gap-2"
            >
              <h3 className="font-semibold">{t("runsLabel")}</h3>
              {s.runs.isPending ? (
                <Skeleton className="h-16" />
              ) : s.runs.isError ? (
                loadError(s.runs)
              ) : runs.length === 0 ? (
                <EmptyState title={t("noRuns")} description={t("noRunsHint")} />
              ) : (
                <ul className="flex flex-col gap-2" data-testid="run-list">
                  {runs.map((r) => (
                    <li key={r.id}>
                      <button
                        type="button"
                        onClick={() =>
                          s.selectRun(s.run === r.id ? null : r.id)
                        }
                        aria-expanded={s.run === r.id}
                        className={`flex min-h-11 w-full flex-wrap items-center justify-between gap-2 rounded-lg border p-3 text-left hover:bg-muted/50 ${s.run === r.id ? "border-primary" : ""}`}
                      >
                        <span className="min-w-0 text-sm break-words">
                          {t("runOrder", {
                            id: r.trigger_ref.split(":").pop() ?? "",
                          })}
                        </span>
                        <Badge variant={tone(r.status)}>
                          {word(t, "runStatus", r.status)}
                        </Badge>
                        <span className="w-full text-xs text-muted-foreground">
                          {t("versionN", { n: r.version })} ·{" "}
                          {when(r.updated_at)}
                        </span>
                      </button>
                      {s.run === r.id ? (
                        <div className="mt-2">
                          {s.moved ? (
                            <Notice
                              variant="success"
                              title={
                                s.moved === "resume"
                                  ? t("resumed")
                                  : t("cancelled")
                              }
                            />
                          ) : null}
                          {s.runDetail.isPending ? (
                            <Skeleton className="h-32" />
                          ) : s.runDetail.isError || !run ? (
                            loadError(s.runDetail)
                          ) : (
                            <RunTimeline
                              t={t}
                              locale={locale}
                              run={run}
                              busy={s.busy}
                              approval={approval}
                              onMove={s.move}
                            />
                          )}
                        </div>
                      ) : null}
                    </li>
                  ))}
                </ul>
              )}
            </section>
          </>
        )}
      </section>
    </div>
  )
}

/**
 * Flow: runs that wait on a person (approval or hand-off), one primary action each. Hidden for
 * members without the integrations view right (the API answers 403).
 */
export function WaitingRuns({
  t,
  runs,
  card,
}: {
  t: Translate
  runs: Query<{ data: WorkflowRunView[] }>
  card(run: WorkflowRunView): React.ReactNode
}) {
  const status = (runs.error as { response?: { status?: number } } | null)
    ?.response?.status
  if (status === 403) return null
  const items = runs.data?.data ?? []
  return (
    <section
      aria-label={t("flowTitle")}
      className="flex flex-col gap-3"
      data-testid="waiting-runs"
    >
      <div className="flex flex-col gap-1">
        <h2 className="text-lg font-semibold">{t("flowTitle")}</h2>
        <p className="text-sm text-muted-foreground">{t("flowIntro")}</p>
      </div>
      {runs.isPending ? (
        <Skeleton className="h-24" />
      ) : runs.isError ? (
        <Notice
          variant="error"
          title={t("loadError")}
          action={
            <Button
              variant="outline"
              size="lg"
              onClick={() => void runs.refetch()}
            >
              {t("retry")}
            </Button>
          }
        >
          {workflowsErrorText(t, runs.error)}
        </Notice>
      ) : items.length === 0 ? (
        <EmptyState title={t("flowEmpty")} description={t("flowEmptyHint")} />
      ) : (
        <ul className="flex flex-col gap-3">
          {items.map((r) => (
            <li
              key={r.id}
              className="flex flex-col gap-2 rounded-lg border p-3"
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="min-w-0 font-medium break-words">
                  {r.definition_title}
                </span>
                <Badge variant="outline">
                  {word(t, "runStatus", r.status)}
                </Badge>
              </div>
              {card(r)}
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}

/** The waiting step of one run in Flow: its approval, or the hand-off with "Mark done". */
export function WaitingStep({
  t,
  locale,
  run,
  busy,
  done,
  error,
  approval,
  onDone,
}: {
  t: Translate
  locale: string
  run: WorkflowRunView
  busy: boolean
  done: boolean
  error: unknown
  approval(requestId: string): React.ReactNode
  onDone(reason: string): void
}) {
  const step = run.steps.find((s) => s.step_no === run.current_step)
  if (!step) return null
  return (
    <ol className="flex flex-col gap-2">
      <RunStepItem t={t} locale={locale} step={step}>
        {run.status === "waiting_approval" && step.approval_request_id
          ? approval(step.approval_request_id)
          : null}
        {run.status === "waiting_handoff" ? (
          done ? (
            <Notice variant="success" title={t("resumed")} />
          ) : (
            <ReasonAction
              t={t}
              id={`flow-resume-${run.id}`}
              label={t("markDone")}
              busy={busy}
              onSubmit={onDone}
            />
          )
        ) : null}
        {error ? (
          <Notice variant="error" title={t("actionError")}>
            {workflowsErrorText(t, error)}
          </Notice>
        ) : null}
      </RunStepItem>
    </ol>
  )
}
