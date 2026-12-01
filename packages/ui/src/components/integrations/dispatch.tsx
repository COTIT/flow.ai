"use client"

import * as React from "react"
import { ArrowLeft } from "lucide-react"

import { Badge } from "../badge"
import { Button } from "../button"
import { EmptyState } from "../empty-state"
import { Input } from "../input"
import { Label } from "../label"
import { Notice } from "../notice"
import { Pager } from "../pager"
import { Skeleton } from "../skeleton"
import { DispatchCreditLine } from "./credit-exposure"
import type {
  DispatchDetailView,
  DispatchLineView,
  DispatchOption,
  DispatchPlanView,
  Translate,
} from "./dispatch-types"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
}

export const STATUSES = [
  "proposed",
  "pending_approval",
  "executing",
  "done",
  "failed",
  "waiting",
  "rejected",
] as const

/** A code as text from `dispatch.<group>.<code>`; unknown codes read as `unknown`. */
function word(
  t: Translate,
  group: string,
  code: string,
  values?: Record<string, string>
) {
  const key = `${group}.${code}`
  return t.has && !t.has(key) ? t(`${group}.unknown`, values) : t(key, values)
}

/** API failure as a sentence; raw codes never reach the screen. */
export function dispatchErrorText(t: Translate, error: unknown) {
  const r = (
    error as {
      response?: { status?: number; data?: { message?: string } }
    } | null
  )?.response
  if ((r?.status === 422 || r?.status === 409) && r.data?.message)
    return r.data.message
  if (r?.status === 404) return t("error.notFound")
  if (r?.status === 403) return t("error.forbidden")
  return t("error.unknown")
}

function tone(
  status: string
): "default" | "secondary" | "destructive" | "outline" {
  if (status === "failed" || status === "rejected") return "destructive"
  if (status === "done") return "secondary"
  return "outline"
}

function useWhen(locale: string, tz: string) {
  return (iso: string | null, withTime = false) =>
    iso
      ? new Intl.DateTimeFormat(locale, {
          dateStyle: "medium",
          ...(withTime ? { timeStyle: "short" } : {}),
          timeZone: tz,
        }).format(new Date(iso))
      : "–"
}

/** The ERP a plan was read from: its `order_ref` starts with the provider. */
function erp(p: { order_ref: string }) {
  if (p.order_ref.startsWith("netsuite:")) return "NetSuite"
  if (p.order_ref.startsWith("zoho_inventory:")) return "Zoho Inventory"
  return "Odoo"
}

/** "80 ordered · 56 available now · 24 due 3 Dec" for one plan. */
function headline(
  t: Translate,
  p: DispatchPlanView,
  when: (iso: string | null) => string
) {
  const s = p.summary
  return t("headline", {
    open: s.open_qty,
    now: s.ship_now_qty,
    later: s.backorder_qty,
    date: when(s.expected_at),
  })
}

/** The check form: pair (when there is more than one) and the order number. One action. */
export function DispatchCheckForm({
  t,
  pairs,
  busy,
  error,
  onCheck,
}: {
  t: Translate
  pairs: { id: string; label: string }[]
  busy: boolean
  error: unknown
  onCheck(pair: string, order: string): void
}) {
  const [pair, setPair] = React.useState("")
  const [order, setOrder] = React.useState("")
  const pairId = pair || pairs[0]?.id || ""
  if (pairs.length === 0)
    return <EmptyState title={t("noPairs")} description={t("noPairsHint")} />
  return (
    <form
      className="flex flex-col gap-2"
      onSubmit={(e) => {
        e.preventDefault()
        if (pairId && order.trim()) onCheck(pairId, order.trim())
      }}
    >
      {pairs.length > 1 ? (
        <div className="flex flex-col gap-1">
          <Label htmlFor="dispatch-pair">{t("pair")}</Label>
          <select
            id="dispatch-pair"
            className="min-h-11 rounded-md border bg-background px-3"
            value={pairId}
            onChange={(e) => setPair(e.target.value)}
          >
            {pairs.map((p) => (
              <option key={p.id} value={p.id}>
                {p.label}
              </option>
            ))}
          </select>
        </div>
      ) : null}
      <Label htmlFor="dispatch-order">{t("order")}</Label>
      <div className="flex gap-2">
        <Input
          id="dispatch-order"
          className="min-h-11 min-w-0 flex-1"
          placeholder="S00042"
          maxLength={100}
          value={order}
          onChange={(e) => setOrder(e.target.value)}
        />
        <Button
          type="submit"
          size="lg"
          className="min-h-11"
          disabled={busy || !order.trim()}
        >
          {busy ? t("checking") : t("check")}
        </Button>
      </div>
      {error ? (
        <Notice variant="error" title={t("checkError")}>
          {dispatchErrorText(t, error)}
        </Notice>
      ) : null}
    </form>
  )
}

/** One order line: open, free now, ship now, backorder, in the line's unit. */
function DispatchLine({
  t,
  line,
  when,
}: {
  t: Translate
  line: DispatchLineView
  when: (iso: string | null) => string
}) {
  return (
    <li
      className="flex flex-col gap-2 rounded-lg border p-3"
      data-testid="dispatch-line"
    >
      <span className="min-w-0 font-medium break-words">
        {line.product_label}
      </span>
      <dl className="grid grid-cols-2 gap-2 text-sm sm:grid-cols-4">
        {(
          [
            ["open", line.open_qty],
            ["free", line.free_now_qty],
            ["shipNow", line.ship_now_qty],
            ["backorder", line.backorder_qty],
          ] as const
        ).map(([k, v]) => (
          <div key={k} className="flex min-w-0 flex-col">
            <dt className="text-muted-foreground">{t(`column.${k}`)}</dt>
            <dd className="break-words tabular-nums">
              {v} {line.uom_label}
            </dd>
          </div>
        ))}
      </dl>
      {line.backorder_qty !== "0" && line.expected_at ? (
        <p className="text-sm text-muted-foreground">
          {t("expected", { date: when(line.expected_at) })}
        </p>
      ) : null}
    </li>
  )
}

/** The status of a plan after the options: waiting, running, done, failed. */
function StatusNotice({
  t,
  p,
  when,
  submitted,
}: {
  t: Translate
  p: DispatchDetailView
  when: (iso: string | null, withTime?: boolean) => string
  submitted: string | null
}) {
  const r = (p.result ?? {}) as {
    pick_list_name?: string
    backorder_name?: string
  }
  switch (p.status) {
    case "pending_approval":
      return (
        <Notice variant="info" title={t("status.pending_approval")}>
          {submitted ? t("sentForApproval") : t("approvalHint")}
        </Notice>
      )
    case "executing":
      return (
        <Notice variant="info" title={t("status.executing")}>
          {t("executingHint")}
        </Notice>
      )
    case "done":
      return (
        <Notice variant="success" title={t("doneTitle")}>
          {t(r.backorder_name ? "doneSplit" : "doneAll", {
            pick: r.pick_list_name ?? p.picking_name ?? "–",
            backorder: r.backorder_name ?? "–",
          })}
        </Notice>
      )
    case "waiting":
      return (
        <Notice variant="info" title={t("status.waiting")}>
          {t("waitingHint", { date: when(p.summary.expected_at) })}
        </Notice>
      )
    case "failed":
      return (
        <Notice variant="error" title={t("status.failed")}>
          {p.execution?.error_detail ?? t("failedHint")}
        </Notice>
      )
    case "rejected":
      return (
        <Notice variant="warning" title={t("status.rejected")}>
          {t("rejectedHint")}
        </Notice>
      )
    case "superseded":
      return (
        <Notice variant="info" title={t("status.superseded")}>
          {t("supersededHint")}
        </Notice>
      )
    default:
      return null
  }
}

/**
 * Order dispatch (WF-08) for Office: check an order, then pick one option. Plans list beside the
 * detail on wide screens, one at a time on a phone. Every number and option comes from the API.
 */
export function DispatchScreen({
  s,
  t,
  locale,
  pairs,
}: {
  s: {
    status: string | null
    setStatus(v: string | null): void
    page: number
    setPage(p: number): void
    list: Query<{
      data: DispatchPlanView[]
      meta?: { last_page?: number }
    }>
    selected: string | null
    select(id: string | null): void
    detail: Query<{ data: DispatchDetailView }>
    checking: boolean
    checkError: unknown
    check(pair: string, order: string): void
    busy: boolean
    error: unknown
    submitted: string | null
    submit(option: DispatchOption): void
    canDecide: boolean
    deciding: boolean
    decideError: unknown
    decide(decision: "approve" | "reject"): void
  }
  t: Translate
  locale: string
  pairs: { id: string; label: string }[]
}) {
  const items = s.list.data?.data ?? []
  const lastPage = s.list.data?.meta?.last_page ?? 1
  const d = s.detail.data?.data
  const when = useWhen(locale, d?.tz ?? "UTC")
  const listWhen = useWhen(locale, items[0]?.tz ?? "UTC")
  return (
    <div className="grid gap-4 md:grid-cols-[minmax(16rem,22rem)_1fr]">
      <section
        aria-label={t("listLabel")}
        className={`flex min-w-0 flex-col gap-3 ${s.selected ? "max-md:hidden" : ""}`}
      >
        <DispatchCheckForm
          t={t}
          pairs={pairs}
          busy={s.checking}
          error={s.checkError}
          onCheck={s.check}
        />
        <div
          role="group"
          aria-label={t("filter")}
          className="flex flex-wrap gap-2"
        >
          {[null, ...STATUSES].map((v) => (
            <Button
              key={v ?? "all"}
              size="sm"
              className="min-h-11 min-w-11"
              variant={s.status === v ? "secondary" : "outline"}
              aria-pressed={s.status === v}
              onClick={() => s.setStatus(v)}
            >
              {v ? word(t, "status", v) : t("all")}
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
            {dispatchErrorText(t, s.list.error)}
          </Notice>
        ) : items.length === 0 ? (
          <EmptyState title={t("empty")} description={t("emptyHint")} />
        ) : (
          <>
            <ul className="flex flex-col gap-2" data-testid="dispatch-table">
              {items.map((p) => (
                <li key={p.id}>
                  <button
                    type="button"
                    onClick={() => s.select(p.id)}
                    aria-current={s.selected === p.id ? "true" : undefined}
                    className={`flex min-h-11 w-full flex-col gap-1 rounded-lg border p-3 text-left hover:bg-muted/50 ${s.selected === p.id ? "border-primary" : ""}`}
                  >
                    <span className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-medium">{p.order_name}</span>
                      <Badge variant={tone(p.status)}>
                        {word(t, "status", p.status)}
                      </Badge>
                    </span>
                    <span className="text-xs text-muted-foreground">
                      {headline(t, p, listWhen)}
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
            {dispatchErrorText(t, s.detail.error)}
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
                {d.order_name}
                {d.picking_name ? (
                  <span className="font-normal text-muted-foreground">
                    {" "}
                    · {t("pickList", { name: d.picking_name })}
                  </span>
                ) : null}
              </h2>
              <p className="text-base" data-testid="dispatch-headline">
                {headline(t, d, when)}
              </p>
              <p className="text-sm text-muted-foreground">
                {t("asOf", { erp: erp(d), when: when(d.as_of, true) })}
                {d.promised_at
                  ? ` · ${t("promised", { date: when(d.promised_at) })}`
                  : ""}
              </p>
            </header>
            {d.blocked_reasons.length ? (
              <Notice variant="warning" title={t("blocked", { erp: erp(d) })}>
                <ul className="list-disc pl-5">
                  {d.blocked_reasons.map((r) => (
                    <li key={r}>{word(t, "reason", r, { erp: erp(d) })}</li>
                  ))}
                </ul>
              </Notice>
            ) : null}
            <DispatchCreditLine credit={d.credit} t={t} />
            <StatusNotice t={t} p={d} when={when} submitted={s.submitted} />
            {d.status === "pending_approval" && s.canDecide ? (
              <div
                role="group"
                aria-label={t("decide")}
                className="flex flex-wrap gap-2"
              >
                <Button
                  size="lg"
                  className="min-h-11"
                  disabled={s.deciding}
                  onClick={() => s.decide("approve")}
                >
                  {t("approve")}
                </Button>
                <Button
                  size="lg"
                  variant="outline"
                  className="min-h-11"
                  disabled={s.deciding}
                  onClick={() => s.decide("reject")}
                >
                  {t("decline")}
                </Button>
              </div>
            ) : null}
            {s.decideError ? (
              <Notice variant="error" title={t("decideError")}>
                {dispatchErrorText(t, s.decideError)}
              </Notice>
            ) : null}
            {s.error ? (
              <Notice variant="error" title={t("submitError")}>
                {dispatchErrorText(t, s.error)}
              </Notice>
            ) : null}
            {d.status === "proposed" && d.options.length ? (
              <div
                role="group"
                aria-label={t("options")}
                className="flex flex-col gap-2"
              >
                {d.options.map((o, i) => (
                  <Button
                    key={o}
                    size="lg"
                    variant={i === 0 ? "default" : "outline"}
                    className="min-h-11 justify-start text-left whitespace-normal"
                    disabled={s.busy}
                    onClick={() => s.submit(o as DispatchOption)}
                  >
                    {t(`option.${o}`, {
                      open: d.summary.open_qty,
                      now: d.summary.ship_now_qty,
                      later: d.summary.backorder_qty,
                      date: when(d.summary.expected_at),
                    })}
                  </Button>
                ))}
                {d.options.some((o) => o !== "wait") ? (
                  <p className="text-sm text-muted-foreground">
                    {t("approvalNote", { erp: erp(d) })}
                  </p>
                ) : null}
              </div>
            ) : null}
            {d.lines?.length ? (
              <ul className="flex flex-col gap-3">
                {d.lines.map((l, i) => (
                  <DispatchLine key={i} t={t} line={l} when={when} />
                ))}
              </ul>
            ) : null}
            {d.steps?.length ? (
              <section aria-label={t("steps")} className="flex flex-col gap-1">
                <h3 className="text-sm font-medium">{t("steps")}</h3>
                <ul
                  className="flex flex-col gap-1 text-sm"
                  data-testid="dispatch-steps"
                >
                  {d.steps.map((st) => (
                    <li
                      key={st.step}
                      className="flex flex-wrap justify-between gap-2"
                    >
                      <span>{word(t, "step", st.step)}</span>
                      <span className="text-muted-foreground">
                        {word(t, "outcome", st.outcome ?? "pending")}
                      </span>
                    </li>
                  ))}
                </ul>
              </section>
            ) : null}
          </>
        )}
      </section>
    </div>
  )
}
