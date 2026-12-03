"use client"

import * as React from "react"

import { formatMoney } from "../../lib/money"
import { Badge } from "../badge"
import { Button } from "../button"
import { Label } from "../label"
import { Notice } from "../notice"
import { Textarea } from "../textarea"
import { ExecutionStatus } from "./execution-status"
import { IncidentBadge } from "./incident-badge"
import { blockedReason, label, systemName } from "./labels"
import type {
  ApprovalRequestView,
  BlockedReasonView,
  ExecutionView,
  ResolveAction,
  Translate,
} from "./types"

export type {
  ApprovalRequestView,
  BlockedReasonView,
  ExecutionView,
  ResolveAction,
  Translate,
}

const statusTone = {
  pending: "gold",
  approved: "teal",
  blocked: "red",
  rejected: "red",
  returned: "slate",
  invalidated: "slate",
} as const

/**
 * One purchase request to decide: the Odoo snapshot (amounts are Odoo's estimate; NetSuite
 * calculates tax), its approval status, and apart from that its NetSuite order. Display only:
 * which buttons show comes from the API (`can_decide`, `allowed_actions`), never from rules here.
 */
export function PurchaseApprovalCard({
  request,
  onApprove,
  onReject,
  onReturn,
  onAction,
  busy,
  error,
  mappingHref,
  t,
  locale,
}: {
  request: ApprovalRequestView
  onApprove?(comment?: string): void
  onReject?(comment: string): void
  onReturn?(comment: string): void
  onAction?(
    action: ResolveAction | "retry",
    reason: string,
    targetId?: string
  ): void
  busy?: boolean
  error?: string | null
  mappingHref?: (b: BlockedReasonView) => string | undefined
  t: Translate
  locale: string
}) {
  const [comment, setComment] = React.useState("")
  const [needComment, setNeedComment] = React.useState(false)
  const commentRef = React.useRef<HTMLTextAreaElement>(null)
  const id = React.useId()
  // The WF-01 snapshot shape; WF-06 and WF-08 requests carry their own (WF-08 has no money).
  const s =
    request.workflow_key === "wf06_replenish" ||
    request.workflow_key === "wf08_dispatch" ||
    request.workflow_key === "wf15_item_onboard" ||
    request.workflow_key === "wf22_return"
      ? undefined
      : request.snapshot
  const rp = replenishment(request)
  const dp = dispatch(request)
  const decimals = s?.currency.decimals ?? request.amount.decimals
  const currency = s?.currency.ref ?? request.amount.currency_ref
  const money = (minor: number) =>
    formatMoney(minor, decimals, currency, locale)
  const needs = (send?: (c: string) => void) => () => {
    if (!comment.trim()) {
      setNeedComment(true)
      commentRef.current?.focus()
      return
    }
    send?.(comment.trim())
  }

  return (
    <article
      aria-labelledby={`${id}-title`}
      className="flex flex-col gap-5"
      data-testid="purchase-approval-card"
    >
      <header className="flex flex-col gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <h2 id={`${id}-title`} className="text-lg font-semibold text-balance">
            {orderName(request, t)}
          </h2>
          <Badge variant={statusTone[request.status] ?? "slate"}>
            {label(t, "approvalStatus", request.status)}
          </Badge>
          {request.open_incidents.map((i) => (
            <IncidentBadge key={i.id} kind={i.kind} status="open" t={t} />
          ))}
        </div>
        {noAmount(request.workflow_key) ? null : (
          <p className="text-2xl font-semibold tabular-nums">
            {money(s?.amount_total_minor ?? request.amount.minor)}
          </p>
        )}
        <p className="text-sm text-muted-foreground">
          {[
            request.requester
              ? t("card.requestedBy", { name: request.requester.name })
              : null,
            request.revision > 1
              ? t("card.revision", { n: request.revision })
              : null,
          ]
            .filter(Boolean)
            .join(" · ")}
        </p>
      </header>

      {request.status === "blocked" && request.blocked_reasons.length ? (
        <Notice variant="warning" title={t("card.blockedTitle")} live={false}>
          <ul className="flex flex-col gap-1">
            {request.blocked_reasons.map((b, i) => {
              const href = mappingHref?.(b)
              return (
                <li key={i} className="flex flex-wrap gap-x-2">
                  <span>
                    {blockedReason(
                      t,
                      b,
                      systemName(t, request.target_provider)
                    )}
                  </span>
                  {href ? (
                    <a
                      className="inline-flex items-center font-medium underline underline-offset-4 max-md:min-h-11"
                      href={href}
                    >
                      {t("card.fixMapping")}
                    </a>
                  ) : null}
                </li>
              )
            })}
          </ul>
        </Notice>
      ) : null}
      {request.status === "invalidated" ? (
        <Notice variant="info" title={t("card.invalidatedTitle")} live={false}>
          {label(t, "invalidated", request.invalidated_reason)}
        </Notice>
      ) : null}

      {rp ? (
        <section
          aria-label={t("card.approval")}
          className="flex flex-col gap-2"
          data-testid="replenish-approval"
        >
          <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
            <dt className="text-muted-foreground">{t("card.product")}</dt>
            <dd className="break-words">{rp.product ?? t("card.noName")}</dd>
            <dt className="text-muted-foreground">{t("card.location")}</dt>
            <dd className="break-words">{rp.location ?? t("card.noName")}</dd>
            <dt className="text-muted-foreground">{t("card.quantity")}</dt>
            <dd className="tabular-nums">
              {trimQty(rp.qty ?? "")} {rp.uom ?? ""}
            </dd>
            <dt className="text-muted-foreground">{t("card.vendor")}</dt>
            <dd className="break-words">{rp.supplier ?? t("card.noName")}</dd>
            <dt className="text-muted-foreground">{t("card.estimate")}</dt>
            <dd className="tabular-nums">
              {rp.est_cost ? `${rp.est_cost} ${rp.currency_ref ?? ""}` : "–"}
            </dd>
          </dl>
          <p className="text-sm text-muted-foreground">
            {t("card.replenishNote", {
              min: trimQty(rp.rationale?.min ?? "–"),
              max: trimQty(rp.rationale?.max ?? "–"),
              forecast: trimQty(rp.rationale?.forecast ?? "–"),
            })}
          </p>
        </section>
      ) : null}

      {dp ? (
        <section
          aria-label={t("card.approval")}
          className="flex flex-col gap-2"
          data-testid="dispatch-approval"
        >
          <p className="text-sm">
            {t(
              `card.dispatchOption.${dp.option === "ship_all" ? "ship_all" : "split"}`,
              {
                pick: dp.picking_name ?? t("card.noName"),
              }
            )}
          </p>
          <ul className="flex flex-col gap-2 text-sm">
            {(dp.lines ?? []).map((l, i) => (
              <li key={i} className="flex flex-col rounded-md border p-2">
                <span className="font-medium break-words">
                  {l.product_label ?? t("card.noName")}
                </span>
                <span className="text-muted-foreground tabular-nums">
                  {t("card.dispatchLine", {
                    now: trimQty(String(l.ship_now_qty ?? "0")),
                    later: trimQty(String(l.backorder_qty ?? "0")),
                    uom: l.uom_label ?? "",
                  })}
                  {Number(l.backorder_qty ?? 0) > 0 && l.expected_at
                    ? ` · ${t("card.dispatchDue", {
                        date: new Intl.DateTimeFormat(locale, {
                          dateStyle: "medium",
                        }).format(new Date(l.expected_at)),
                      })}`
                    : ""}
                </span>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {s ? (
        <section
          aria-label={t("card.approval")}
          className="flex flex-col gap-3"
        >
          <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
            <dt className="text-muted-foreground">{t("card.vendor")}</dt>
            <dd>{s.vendor.label ?? t("card.noName")}</dd>
            <dt className="text-muted-foreground">{t("card.company")}</dt>
            <dd>{s.company.label ?? t("card.noName")}</dd>
          </dl>
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <caption className="sr-only">{t("card.lines")}</caption>
              <thead className="text-left text-muted-foreground">
                <tr>
                  <th className="py-1 pr-2 font-medium">{t("card.product")}</th>
                  <th className="py-1 pr-2 text-right font-medium">
                    {t("card.quantity")}
                  </th>
                  <th className="py-1 text-right font-medium">
                    {t("card.subtotal")}
                  </th>
                </tr>
              </thead>
              <tbody>
                {s.lines.map((l) => (
                  <tr key={l.source_line_id} className="border-t">
                    <td className="py-1 pr-2">
                      {l.product.label ?? t("card.noName")}
                    </td>
                    <td className="py-1 pr-2 text-right tabular-nums">
                      {trimQty(l.quantity)} {l.uom.label ?? ""}
                    </td>
                    <td className="py-1 text-right tabular-nums">
                      {money(l.subtotal_minor)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <dl className="grid grid-cols-[1fr_auto] gap-x-4 gap-y-1 text-sm tabular-nums">
            <dt>{t("card.untaxed")}</dt>
            <dd className="text-right">{money(s.amount_untaxed_minor)}</dd>
            <dt>{t("card.tax")}</dt>
            <dd className="text-right">{money(s.amount_tax_minor)}</dd>
            <dt className="font-medium">{t("card.total")}</dt>
            <dd className="text-right font-medium">
              {money(s.amount_total_minor)}
            </dd>
          </dl>
          <p className="text-sm text-muted-foreground">
            {t("card.taxNote", {
              system: systemName(t, request.target_provider),
            })}
          </p>
        </section>
      ) : null}

      {request.decision ? (
        <p className="text-sm">
          {t("card.decided", {
            decision: t(
              `card.decision${request.decision.decision[0]!.toUpperCase()}${request.decision.decision.slice(1)}`
            ),
            name: request.decision.actor.name,
          })}
          {request.decision.comment ? ` · ${request.decision.comment}` : ""}
        </p>
      ) : null}

      {error ? (
        <div role="alert">
          <Notice variant="error" title={error} live={false} />
        </div>
      ) : null}

      {request.status === "pending" && !request.can_decide ? (
        <Notice variant="info" live={false} title={t("card.noRight")} />
      ) : null}

      {request.can_decide ? (
        <section className="flex flex-col gap-2" aria-label={t("card.approve")}>
          <Label htmlFor={`${id}-comment`}>{t("card.commentOptional")}</Label>
          <Textarea
            ref={commentRef}
            id={`${id}-comment`}
            value={comment}
            aria-invalid={needComment && !comment.trim() ? true : undefined}
            aria-describedby={needComment ? `${id}-need` : undefined}
            onChange={(e) => setComment(e.target.value)}
          />
          {needComment && !comment.trim() ? (
            <p id={`${id}-need`} className="text-sm text-destructive">
              {t("card.commentNeeded")}
            </p>
          ) : null}
          <div className="flex flex-wrap gap-2">
            <Button
              size="lg"
              className="min-h-11 px-5"
              disabled={busy}
              onClick={() => onApprove?.(comment.trim() || undefined)}
            >
              {t("card.approve")}
            </Button>
            <Button
              size="lg"
              variant="outline"
              className="min-h-11"
              disabled={busy}
              onClick={needs(onReturn)}
            >
              {t("card.return")}
            </Button>
            <Button
              size="lg"
              variant="destructive"
              className="min-h-11"
              disabled={busy}
              onClick={needs(onReject)}
            >
              {t("card.reject")}
            </Button>
          </div>
        </section>
      ) : null}

      <ExecutionStatus
        execution={request.execution}
        onAction={onAction}
        busy={busy}
        system={
          request.target_provider
            ? systemName(t, request.target_provider)
            : undefined
        }
        t={t}
      />
    </article>
  )
}

type ReplenishSnapshot = {
  product?: string | null
  location?: string | null
  supplier?: string | null
  uom?: string | null
  qty?: string | null
  currency_ref?: string | null
  est_cost?: string | null
  rationale?: {
    min?: string | null
    max?: string | null
    forecast?: string | null
  }
}

/** The WF-06 proposal inside a replenishment request's snapshot (decimals as strings). */
function replenishment(r: ApprovalRequestView): ReplenishSnapshot | undefined {
  if (r.workflow_key !== "wf06_replenish") return undefined
  return (r.snapshot as unknown as { proposal?: ReplenishSnapshot } | undefined)
    ?.proposal
}

type DispatchSnapshot = {
  order_name?: string | null
  picking_name?: string | null
  option?: string | null
  lines?: {
    product_label?: string | null
    uom_label?: string | null
    ship_now_qty?: string | number | null
    backorder_qty?: string | number | null
    expected_at?: string | null
  }[]
}

/** The WF-08 plan inside a dispatch request's snapshot. */
function dispatch(r: ApprovalRequestView): DispatchSnapshot | undefined {
  if (r.workflow_key !== "wf08_dispatch") return undefined
  return (r.snapshot as unknown as { dispatch?: DispatchSnapshot } | undefined)
    ?.dispatch
}

/** WF-08 and WF-15 requests carry no money (amount 0, `XXX`). */
export const noAmount = (key: string) =>
  key === "wf08_dispatch" || key === "wf15_item_onboard"

/** "Odoo order P00018", from the snapshot name or the subject's last segment. */
export function orderName(r: ApprovalRequestView, t: Translate) {
  // list rows carry no snapshot: the item name shows on the opened card only
  if (r.workflow_key === "wf15_item_onboard") {
    const p = (
      r.snapshot as unknown as
        { proposal?: { label?: string; targets?: unknown[] } } | undefined
    )?.proposal
    return p?.label
      ? t("card.item", { name: p.label, n: p.targets?.length ?? 0 })
      : t("card.itemUnnamed")
  }
  // list rows carry no snapshot: the invoice number shows on the opened card only
  if (r.workflow_key === "wf22_return") {
    const invoice = (
      r.snapshot as unknown as
        { proposal?: { invoice_label?: string } } | undefined
    )?.proposal?.invoice_label
    return invoice ? t("card.return", { invoice }) : t("card.returnUnnamed")
  }
  // list rows carry no snapshot: the product name shows on the opened card only
  if (r.workflow_key === "wf06_replenish") {
    const product = replenishment(r)?.product
    return product
      ? t("card.replenishment", { name: product })
      : t("card.replenishmentUnnamed")
  }
  // list rows carry no snapshot: the order name shows on the opened card only
  if (r.workflow_key === "wf08_dispatch") {
    const order = dispatch(r)?.order_name
    return order
      ? t("card.dispatch", { name: order })
      : t("card.dispatchUnnamed")
  }
  const name = r.snapshot?.source?.name ?? r.subject_ref.split(":").pop()
  return name ? t("card.order", { name }) : t("card.orderUnnamed")
}

// "2.00000000" → "2": display only; the API's decimal string is never turned into a float.
const trimQty = (q: string) => (q.includes(".") ? q.replace(/\.?0+$/, "") : q)
