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
  MatchDetailView,
  MatchLineView,
  MatchResult,
  MatchSummaryView,
  ReviewCaseView,
  Translate,
} from "./matching-types"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
}

export const RESULTS: MatchResult[] = [
  "mismatch",
  "unverifiable",
  "awaiting_receipt",
  "awaiting_bill",
  "within_tolerance",
  "matched",
]

/** A code as text from `matching.<group>.<code>`; unknown codes read as `unknown`. */
function word(t: Translate, group: string, code: string) {
  const key = `${group}.${code}`
  return t.has && !t.has(key) ? t(`${group}.unknown`) : t(key)
}

/** API failure as a sentence; raw codes never reach the screen. */
export function matchingErrorText(t: Translate, error: unknown) {
  const r = (
    error as {
      response?: {
        status?: number
        data?: { message?: string; code?: string }
      }
    } | null
  )?.response
  const code = r?.data?.code
  if (code === "snapshot_stale") return t("error.stale")
  if (code === "review_case_already_decided") return t("error.decided")
  if (r?.status === 422 && r.data?.message) return r.data.message
  if (r?.status === 404) return t("error.notFound")
  if (r?.status === 403) return t("error.forbidden")
  return t("error.unknown")
}

function tone(
  result: string
): "default" | "secondary" | "destructive" | "outline" {
  if (result === "mismatch" || result === "unverifiable") return "destructive"
  if (result === "matched" || result === "within_tolerance") return "secondary"
  return "outline"
}

/** Ordered / received / billed for one PO line, in the line's own unit. */
function MatchLine({
  t,
  line,
  children,
}: {
  t: Translate
  line: MatchLineView
  children?: React.ReactNode
}) {
  const unit = line.uom_label ? ` ${line.uom_label}` : ""
  return (
    <li
      className="flex flex-col gap-3 rounded-lg border p-3"
      data-testid="match-line"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="min-w-0 font-medium break-words">
          {line.product_label ?? t("unknownProduct")}
        </span>
        <Badge variant={tone(line.result)}>
          {word(t, "result", line.result)}
        </Badge>
      </div>
      <dl className="grid grid-cols-3 gap-2 text-sm">
        {(
          [
            ["ordered", line.ordered_qty],
            ["received", line.received_qty],
            ["billed", line.billed_qty],
          ] as const
        ).map(([k, v]) => (
          <div key={k} className="flex min-w-0 flex-col">
            <dt className="text-muted-foreground">
              {t(`column.${k}`)}
              {line.control === k ? ` · ${t("control")}` : ""}
            </dt>
            <dd className="break-words tabular-nums">
              {v}
              {unit}
            </dd>
          </div>
        ))}
      </dl>
      {line.draft_billed ? (
        <p className="text-sm text-muted-foreground">{t("draftBill")}</p>
      ) : null}
      {line.ordered_amount || line.billed_amount ? (
        <p className="text-sm text-muted-foreground">
          {t("amounts", {
            ordered: line.ordered_amount ?? "–",
            billed: line.billed_amount ?? "–",
          })}
        </p>
      ) : null}
      {line.reasons.length ? (
        <ul className="flex flex-wrap gap-2">
          {line.reasons.map((r) => (
            <li key={r}>
              <Badge variant="outline">{word(t, "reason", r)}</Badge>
            </li>
          ))}
        </ul>
      ) : null}
      {line.sources.length ? (
        <p className="text-xs break-words text-muted-foreground">
          {t("sources")}: {line.sources.map((s) => s.label).join(", ")}
        </p>
      ) : null}
      {children}
    </li>
  )
}

/** One review case: the readable summary, its history, and the two decisions. */
export function ReviewCaseCard({
  t,
  locale,
  c,
  busy,
  onDecide,
}: {
  t: Translate
  locale: string
  c: ReviewCaseView
  busy: boolean
  onDecide(decision: "accept" | "request_correction", reason: string): void
}) {
  const [reason, setReason] = React.useState("")
  const id = `case-reason-${c.id}`
  const when = (iso: string) =>
    new Intl.DateTimeFormat(locale, {
      dateStyle: "medium",
      timeStyle: "short",
    }).format(new Date(iso))
  const summary =
    typeof c.evidence.summary === "string" ? c.evidence.summary : null
  const open = c.status === "open"
  return (
    <div
      className="flex flex-col gap-2 rounded-md bg-muted/40 p-3"
      data-testid="review-case"
    >
      <div className="flex flex-wrap items-center gap-2">
        <span className="font-medium">{word(t, "reason", c.reason)}</span>
        <Badge variant="outline">{word(t, "caseStatus", c.status)}</Badge>
      </div>
      {summary ? <p className="text-sm">{summary}</p> : null}
      <p className="text-xs text-muted-foreground">
        {t("asOf", { when: when(c.as_of) })}
      </p>
      {c.decisions.map((d, i) => (
        <p key={i} className="text-xs text-muted-foreground">
          {word(t, "decision", d.decision)}
          {d.actor ? ` · ${d.actor.name}` : ""}
          {d.reason ? ` · ${d.reason}` : ""} · {when(d.created_at)}
        </p>
      ))}
      {open ? (
        <form
          className="flex flex-col gap-2"
          onSubmit={(e) => {
            e.preventDefault()
            onDecide("accept", reason)
          }}
        >
          <Label htmlFor={id}>{t("reasonLabel")}</Label>
          <Textarea
            id={id}
            value={reason}
            maxLength={2000}
            onChange={(e) => setReason(e.target.value)}
          />
          <div className="flex flex-wrap gap-2">
            <Button
              type="submit"
              size="lg"
              className="min-h-11"
              disabled={busy || !reason.trim()}
            >
              {t("accept")}
            </Button>
            <Button
              type="button"
              size="lg"
              variant="outline"
              className="min-h-11"
              disabled={busy || !reason.trim()}
              onClick={() => onDecide("request_correction", reason)}
            >
              {t("requestCorrection")}
            </Button>
          </div>
        </form>
      ) : null}
    </div>
  )
}

/** The PO list: one row per PO with its worst line result and open case count. */
export function MatchTable({
  t,
  locale,
  items,
  selected,
  onSelect,
}: {
  t: Translate
  locale: string
  items: MatchSummaryView[]
  selected: string | null
  onSelect(poRef: string): void
}) {
  const when = (iso: string) =>
    new Intl.DateTimeFormat(locale, {
      dateStyle: "medium",
      timeStyle: "short",
    }).format(new Date(iso))
  return (
    <ul className="flex flex-col gap-2" data-testid="match-table">
      {items.map((m) => (
        <li key={m.po_ref}>
          <button
            type="button"
            onClick={() => onSelect(m.po_ref)}
            aria-current={selected === m.po_ref ? "true" : undefined}
            className={`flex min-h-11 w-full flex-col gap-1 rounded-lg border p-3 text-left hover:bg-muted/50 ${selected === m.po_ref ? "border-primary" : ""}`}
          >
            <span className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-medium">{m.po_name ?? t("unnamedPo")}</span>
              <Badge variant={tone(m.worst_result)}>
                {word(t, "result", m.worst_result)}
              </Badge>
            </span>
            <span className="text-xs text-muted-foreground">
              {m.currency_ref} · {t("openCases", { count: m.open_cases })} ·{" "}
              {t("asOf", { when: when(m.as_of) })}
            </span>
          </button>
        </li>
      ))}
    </ul>
  )
}

/**
 * PO, receipt and bill matching (WF-02) for Office: result filter, PO list beside the detail on
 * wide screens, one at a time on a phone. Read-only against Odoo; the API decides every result.
 */
export function MatchingScreen({
  s,
  t,
  locale,
}: {
  s: {
    result: MatchResult | null
    setResult(r: MatchResult | null): void
    page: number
    setPage(p: number): void
    list: Query<{
      data: MatchSummaryView[]
      meta?: { last_page?: number; total?: number }
    }>
    selected: string | null
    select(poRef: string | null): void
    detail: Query<{ data: MatchDetailView }>
    cases: Query<{ data: ReviewCaseView[] }>
    busy: boolean
    error: unknown
    done: boolean
    decide(
      id: string,
      readRun: string,
      decision: "accept" | "request_correction",
      reason: string
    ): void
    rerun(): void
    rerunDone: boolean
  }
  t: Translate
  locale: string
}) {
  const items = s.list.data?.data ?? []
  const lastPage = s.list.data?.meta?.last_page ?? 1
  const d = s.detail.data?.data
  const cases = s.cases.data?.data ?? []
  return (
    <div className="grid gap-4 md:grid-cols-[minmax(16rem,22rem)_1fr]">
      <section
        aria-label={t("listLabel")}
        className={`flex min-w-0 flex-col gap-3 ${s.selected ? "max-md:hidden" : ""}`}
      >
        <div
          role="group"
          aria-label={t("filter")}
          className="flex flex-wrap gap-2"
        >
          {[null, ...RESULTS].map((r) => (
            <Button
              key={r ?? "all"}
              size="sm"
              className="min-h-11 min-w-11"
              variant={s.result === r ? "secondary" : "outline"}
              aria-pressed={s.result === r}
              onClick={() => s.setResult(r)}
            >
              {r ? word(t, "result", r) : t("all")}
            </Button>
          ))}
        </div>
        {s.list.isPending ? (
          <div className="flex flex-col gap-2">
            <Skeleton className="h-16" />
            <Skeleton className="h-16" />
          </div>
        ) : s.list.isError ? (
          <Notice
            variant="error"
            title={t("loadError")}
            action={
              <Button
                variant="outline"
                size="lg"
                onClick={() => void s.list.refetch()}
              >
                {t("retry")}
              </Button>
            }
          >
            {matchingErrorText(t, s.list.error)}
          </Notice>
        ) : items.length === 0 ? (
          <EmptyState title={t("empty")} description={t("emptyHint")} />
        ) : (
          <>
            <MatchTable
              t={t}
              locale={locale}
              items={items}
              selected={s.selected}
              onSelect={s.select}
            />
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
        className={`flex min-w-0 flex-col gap-3 ${s.selected ? "" : "max-md:hidden"}`}
      >
        {!s.selected ? (
          <EmptyState title={t("pick")} description={t("pickHint")} />
        ) : s.detail.isPending ? (
          <Skeleton className="h-64" />
        ) : s.detail.isError || !d ? (
          <Notice
            variant="error"
            title={t("loadError")}
            action={
              <Button
                variant="outline"
                size="lg"
                onClick={() => void s.detail.refetch()}
              >
                {t("retry")}
              </Button>
            }
          >
            {matchingErrorText(t, s.detail.error)}
          </Notice>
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
              <h2 className="text-lg font-semibold">
                {d.po_name ?? t("unnamedPo")}
              </h2>
              <p className="text-sm text-muted-foreground">
                {t("asOf", {
                  when: new Intl.DateTimeFormat(locale, {
                    dateStyle: "medium",
                    timeStyle: "short",
                  }).format(new Date(d.as_of)),
                })}{" "}
                · {t("currency", { currency: d.currency_ref })}
              </p>
              <p className="text-sm text-muted-foreground">
                {t("verifiedNote")}
              </p>
              {d.payment_state ? (
                <p className="text-sm">
                  {t("paymentState")}:{" "}
                  {d.payment_state
                    .split(", ")
                    .map((p) => word(t, "payment", p))
                    .join(", ")}
                </p>
              ) : null}
            </header>
            {d.worst_result === "unverifiable" ? (
              <Notice variant="warning" title={t("unverifiable")}>
                {t("unverifiableHint")}
              </Notice>
            ) : null}
            {s.done ? <Notice variant="success" title={t("decided")} /> : null}
            {s.rerunDone ? (
              <Notice variant="info" title={t("rerunQueued")} />
            ) : null}
            {s.error ? (
              <Notice variant="error" title={t("decideError")}>
                {matchingErrorText(t, s.error)}
              </Notice>
            ) : null}
            <div>
              <Button
                variant="outline"
                size="lg"
                className="min-h-11"
                onClick={s.rerun}
              >
                {t("rerun")}
              </Button>
            </div>
            {d.lines.length === 0 ? (
              <EmptyState title={t("noLines")} description={t("noLinesHint")} />
            ) : (
              <ul className="flex flex-col gap-3">
                {d.lines.map((l) => (
                  <MatchLine key={l.po_line_ref} t={t} line={l}>
                    {cases
                      .filter((c) => c.subject_ref === l.po_line_ref)
                      .map((c) => (
                        <ReviewCaseCard
                          key={c.id}
                          t={t}
                          locale={locale}
                          c={c}
                          busy={s.busy}
                          onDecide={(decision, reason) =>
                            s.decide(c.id, c.read_run_id, decision, reason)
                          }
                        />
                      ))}
                  </MatchLine>
                ))}
              </ul>
            )}
          </>
        )}
      </section>
    </div>
  )
}
