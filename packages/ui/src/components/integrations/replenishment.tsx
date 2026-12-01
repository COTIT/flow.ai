"use client"

import * as React from "react"

import { Badge } from "../badge"
import { Button } from "../button"
import { EmptyState } from "../empty-state"
import { Label } from "../label"
import { Notice } from "../notice"
import { Pager } from "../pager"
import { Skeleton } from "../skeleton"
import { Textarea } from "../textarea"
import { ExecutionStatus } from "../business-approvals/execution-status"
import { systemName } from "../business-approvals/labels"
import type { ExecutionView } from "../business-approvals/types"
import type {
  PairOption,
  ProposalStatus,
  ReplenishProposalView,
  Translate,
} from "./replenishment-types"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
}

export const STATUSES: ProposalStatus[] = [
  "draft",
  "blocked",
  "pending_approval",
  "executing",
  "done",
  "rejected",
  "failed",
  "superseded",
]

/** A code as text from `replenishment.<group>.<code>`; unknown codes read as `unknown`. */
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
export function replenishmentErrorText(t: Translate, error: unknown) {
  const r = (
    error as {
      response?: { status?: number; data?: { message?: string; code?: string } }
    } | null
  )?.response
  if (r?.data?.code === "proposal_state_changed") return t("error.changed")
  if (r?.status === 422 && r.data?.message) return r.data.message
  if (r?.status === 404) return t("error.notFound")
  if (r?.status === 403) return t("error.forbidden")
  return t("error.unknown")
}

function tone(
  status: string
): "default" | "secondary" | "destructive" | "outline" {
  if (status === "blocked" || status === "failed") return "destructive"
  if (status === "done") return "secondary"
  if (status === "draft" || status === "pending_approval") return "default"
  return "outline"
}

// "20.00000000" → "20": display only; the API's decimal string is never turned into a float.
const trim = (q: string | null) =>
  q == null ? "–" : q.includes(".") ? q.replace(/\.?0+$/, "") : q

/** One proposal: the source system's numbers, the vendor estimate, blocks, and the next step. */
function ProposalCard({
  p,
  t,
  tx,
  locale,
  busy,
  onSubmit,
  onAcknowledge,
  approvalsHref,
  office,
  newPurchaseHref,
}: {
  p: ReplenishProposalView
  t: Translate
  tx: Translate
  locale: string
  busy: boolean
  onSubmit(id: string): void
  onAcknowledge(id: string, reason: string): void
  approvalsHref?: string
  /** A Sayla Office pair: its blocked reasons say how to fix them in Sayla Office. */
  office?: boolean
  newPurchaseHref?: string
}) {
  const id = React.useId()
  const [reason, setReason] = React.useState("")
  const unit = p.uom_label ? ` ${p.uom_label}` : ""
  const needsAck = p.blocked_reasons.includes(
    "netsuite_on_order_unacknowledged"
  )
  const asOf = p.as_of
    ? new Intl.DateTimeFormat(locale, {
        year: "numeric",
        month: "short",
        day: "numeric",
        hour: "2-digit",
        minute: "2-digit",
        timeZoneName: "short",
      }).format(new Date(p.as_of))
    : null
  return (
    <li
      className="flex flex-col gap-4 rounded-lg border p-4"
      data-testid="replenish-proposal"
      aria-labelledby={`${id}-title`}
    >
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div className="flex min-w-0 flex-col">
          <h3 id={`${id}-title`} className="font-medium break-words">
            {p.product_label || t("unknownProduct")}
          </h3>
          <p className="text-sm break-words text-muted-foreground">
            {p.location_label}
          </p>
        </div>
        <Badge variant={tone(p.status)}>{word(t, "status", p.status)}</Badge>
      </div>

      <p className="text-2xl font-semibold tabular-nums">
        {t("order", { qty: trim(p.qty), unit })}
      </p>

      <dl
        className="grid grid-cols-2 gap-x-4 gap-y-1 text-sm sm:grid-cols-3"
        aria-label={t("why")}
      >
        {(
          [
            ["min", p.rationale.min],
            ["max", p.rationale.max],
            ["forecast", p.rationale.forecast],
            ["inProgress", p.rationale.in_progress],
            ["qtyToOrder", p.rationale.qty_to_order],
          ] as const
        ).map(([k, v]) => (
          <div key={k} className="flex min-w-0 flex-col">
            <dt className="text-muted-foreground">{t(`calc.${k}`)}</dt>
            <dd className="tabular-nums">
              {trim(v)}
              {unit}
            </dd>
          </div>
        ))}
      </dl>

      <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
        <dt className="text-muted-foreground">{t("vendor")}</dt>
        <dd className="break-words">{p.supplier_label ?? t("noVendor")}</dd>
        <dt className="text-muted-foreground">{t("unitPrice")}</dt>
        <dd className="tabular-nums">
          {p.unit_price ? `${p.unit_price} ${p.currency_ref ?? ""}` : "–"}
        </dd>
        <dt className="text-muted-foreground">{t("estimate")}</dt>
        <dd className="font-medium tabular-nums">
          {p.est_cost ? `${p.est_cost} ${p.currency_ref ?? ""}` : "–"}
        </dd>
        <dt className="text-muted-foreground">{t("netsuiteOnOrder")}</dt>
        <dd className="tabular-nums">
          {p.netsuite_on_order == null
            ? t("notChecked")
            : `${trim(p.netsuite_on_order)}${unit}`}
        </dd>
      </dl>
      <p className="text-xs text-muted-foreground">
        {[asOf ? t("asOf", { when: asOf }) : null, t("estimateNote")]
          .filter(Boolean)
          .join(" · ")}
      </p>

      {p.blocked_reasons.length ? (
        <Notice variant="warning" live={false} title={t("blockedTitle")}>
          <ul className="flex flex-col gap-1">
            {p.blocked_reasons.map((r) =>
              office && r === "missing_supplier" ? (
                <li key={r} className="flex flex-col gap-1">
                  {t("officeMissingSupplier")}
                  {newPurchaseHref ? (
                    <a
                      className="inline-flex min-h-11 items-center font-medium underline underline-offset-4"
                      href={newPurchaseHref}
                    >
                      {t("newPurchase")}
                    </a>
                  ) : null}
                </li>
              ) : (
                <li key={r}>
                  {word(t, "reason", r, {
                    source: word(t, "source", p.source_provider),
                  })}
                </li>
              )
            )}
          </ul>
        </Notice>
      ) : null}
      {p.acknowledged_reason ? (
        <p className="text-sm text-muted-foreground">
          {t("acknowledged", { reason: p.acknowledged_reason })}
        </p>
      ) : null}

      {needsAck ? (
        <form
          className="flex flex-col gap-2"
          onSubmit={(e) => {
            e.preventDefault()
            if (reason.trim()) onAcknowledge(p.id, reason.trim())
          }}
        >
          <Label htmlFor={`${id}-ack`}>{t("ackLabel")}</Label>
          <Textarea
            id={`${id}-ack`}
            value={reason}
            onChange={(e) => setReason(e.target.value)}
          />
          <Button
            type="submit"
            size="lg"
            variant="outline"
            className="min-h-11 self-start"
            disabled={busy || !reason.trim()}
          >
            {t("acknowledge")}
          </Button>
        </form>
      ) : null}

      {p.status === "draft" ? (
        <Button
          size="lg"
          className="min-h-11 self-start px-5"
          disabled={busy}
          onClick={() => onSubmit(p.id)}
        >
          {t("submit")}
        </Button>
      ) : null}
      {p.status === "pending_approval" ? (
        <Notice variant="info" live={false} title={t("waiting")}>
          {approvalsHref ? (
            <a
              className="inline-flex min-h-11 items-center font-medium underline underline-offset-4"
              href={approvalsHref}
            >
              {t("openApprovals")}
            </a>
          ) : null}
        </Notice>
      ) : null}
      {p.result_rfq_ref ? (
        <p className="text-sm">
          {t("rfqCreated", { rfq: p.result_rfq_ref.split(":").pop() ?? "" })}
        </p>
      ) : null}
      {p.execution ? (
        <ExecutionStatus execution={p.execution as ExecutionView} t={tx} />
      ) : null}
    </li>
  )
}

/**
 * Low-stock replenishment (WF-06): one card per Odoo reorder rule that needs stock. Quantities are
 * Odoo's own `qty_to_order`; the cost is an SQL-rounded estimate. Submit asks for approval; Odoo
 * drafts the request for quotation only after approval. Display only: rules live in the API.
 */
export function ReplenishmentScreen({
  s,
  t,
  tx,
  locale,
  approvalsHref,
  officeSources,
  newPurchaseHref,
}: {
  s: {
    pairs: Query<{ data: PairOption[] }>
    status: ProposalStatus | null
    setStatus(s: ProposalStatus | null): void
    page: number
    setPage(p: number): void
    list: Query<{
      data: ReplenishProposalView[]
      meta?: { last_page?: number; total?: number }
    }>
    busy: boolean
    error: unknown
    done: "submitted" | "acknowledged" | "scanQueued" | null
    scan(pair: string): void
    submit(id: string): void
    acknowledge(id: string, reason: string): void
  }
  t: Translate
  /** `businessApprovals` messages for the execution panel. */
  tx: Translate
  locale: string
  approvalsHref?: string
  /** Ids of Sayla Office connections: pairs from them are Office pairs. */
  officeSources?: string[]
  newPurchaseHref?: string
}) {
  const items = s.list.data?.data ?? []
  const lastPage = s.list.data?.meta?.last_page ?? 1
  const pairs = s.pairs.data?.data ?? []
  const officePairs = new Set(
    pairs
      .filter((p) => p.source && officeSources?.includes(p.source))
      .map((p) => p.id)
  )
  return (
    <div className="flex flex-col gap-4">
      <Notice variant="info" live={false} title={t("verifiedNote")}>
        {t("netsuiteNote")}
      </Notice>
      <section
        aria-label={t("scanLabel")}
        className="flex flex-wrap items-center gap-2"
      >
        {s.pairs.isPending ? (
          <Skeleton className="h-11 w-40" />
        ) : pairs.length ? (
          pairs.map((p) => (
            <Button
              key={p.id}
              size="lg"
              variant="outline"
              className="min-h-11"
              disabled={s.busy}
              onClick={() => s.scan(p.id)}
            >
              {t(pairs.length > 1 ? "scanPair" : "scan", {
                pair: p.label,
                system: systemName(
                  tx,
                  officePairs.has(p.id) ? "office" : "odoo"
                ),
              })}
            </Button>
          ))
        ) : (
          <p className="text-sm text-muted-foreground">{t("noPair")}</p>
        )}
      </section>
      <div role="status">
        {s.done ? (
          <Notice variant="success" live={false} title={t(`done.${s.done}`)} />
        ) : null}
      </div>
      {s.error ? (
        <div role="alert">
          <Notice
            variant="error"
            live={false}
            title={replenishmentErrorText(t, s.error)}
          />
        </div>
      ) : null}
      <div
        role="group"
        aria-label={t("filter")}
        className="flex flex-wrap gap-2"
      >
        {[null, ...STATUSES].map((st) => (
          <Button
            key={st ?? "all"}
            size="sm"
            className="min-h-11 min-w-11"
            variant={s.status === st ? "secondary" : "outline"}
            aria-pressed={s.status === st}
            onClick={() => s.setStatus(st)}
          >
            {st ? word(t, "status", st) : t("all")}
          </Button>
        ))}
      </div>
      {s.list.isPending ? (
        <div className="flex flex-col gap-2" aria-label={t("loading")}>
          <Skeleton className="h-40" />
          <Skeleton className="h-40" />
        </div>
      ) : s.list.isError ? (
        <Notice
          variant="error"
          title={t("loadError")}
          action={
            <Button
              variant="outline"
              size="lg"
              className="min-h-11"
              onClick={() => void s.list.refetch()}
            >
              {t("retry")}
            </Button>
          }
        >
          {replenishmentErrorText(t, s.list.error)}
        </Notice>
      ) : items.length ? (
        <>
          <ul className="flex flex-col gap-3" aria-label={t("listLabel")}>
            {items.map((p) => (
              <ProposalCard
                key={p.id}
                p={p}
                t={t}
                tx={tx}
                locale={locale}
                busy={s.busy}
                onSubmit={s.submit}
                onAcknowledge={s.acknowledge}
                approvalsHref={approvalsHref}
                office={officePairs.has(p.pair_id)}
                newPurchaseHref={newPurchaseHref}
              />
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
      ) : (
        <EmptyState title={t("empty")} description={t("emptyHint")} />
      )}
    </div>
  )
}
