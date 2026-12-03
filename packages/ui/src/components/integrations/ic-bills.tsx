"use client"

import * as React from "react"

import { Badge } from "../badge"
import { Button } from "../button"
import { ConfirmDialog } from "../confirm-dialog"
import { EmptyState } from "../empty-state"
import { Label } from "../label"
import { Notice } from "../notice"
import { Pager } from "../pager"
import { Skeleton } from "../skeleton"
import { ExecutionStatus } from "../business-approvals/execution-status"
import type { ExecutionView } from "../business-approvals/types"
import type { IcProposalView, IcStatus, Translate } from "./ic-bills-types"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
}

export const IC_STATUSES: IcStatus[] = [
  "draft",
  "blocked",
  "pending_approval",
  "executing",
  "done",
  "rejected",
  "failed",
  "superseded",
]

const ERP: Record<string, string> = {
  netsuite: "NetSuite",
  erpnext: "ERPNext",
  zoho_inventory: "Zoho Inventory",
  odoo: "Odoo",
  office: "Sayla Office",
}

/** A code as text from `icBills.<group>.<code>`; unknown codes read as `unknown`. */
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
export function icBillsErrorText(t: Translate, error: unknown) {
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

// "10.000" → "10": display only; the API's decimal string is never turned into a float.
const trim = (q: string | null) =>
  q == null ? "–" : q.includes(".") ? q.replace(/\.?0+$/, "") : q

function Proposal({
  p,
  t,
  tx,
  locale,
  entity,
  submitting,
  onSubmit,
  handOffErps,
  testId,
}: {
  p: IcProposalView
  t: Translate
  tx: Translate
  locale: string
  entity(id: string): string
  submitting: boolean
  onSubmit(p: IcProposalView): void
  handOffErps: string[]
  testId: string
}) {
  const id = React.useId()
  const erp = ERP[p.target_provider] ?? p.target_provider
  const handOff = handOffErps.includes(p.target_provider)
  const asOf = p.as_of
    ? new Intl.DateTimeFormat(locale, {
        dateStyle: "medium",
        timeStyle: "short",
      }).format(new Date(p.as_of))
    : null
  const tone =
    p.status === "blocked" || p.status === "failed" ? "destructive" : "outline"
  return (
    <li
      className="flex flex-col gap-4 rounded-lg border p-4"
      data-testid={testId}
      aria-labelledby={`${id}-title`}
    >
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div className="flex min-w-0 flex-col">
          <h3 id={`${id}-title`} className="font-medium break-words">
            {t("invoice", { label: p.source_label ?? p.source_record_ext_id })}
          </h3>
          <p className="text-sm break-words text-muted-foreground">
            {t("route", {
              from: entity(p.source_entity_id),
              to: entity(p.target_entity_id),
              erp,
            })}
          </p>
        </div>
        <Badge variant={tone}>{word(t, "status", p.status)}</Badge>
      </div>
      <p className="text-2xl font-semibold tabular-nums">
        {t("amount", { amount: p.amount, currency: p.currency_ref })}
      </p>
      {p.lines.length ? (
        <ul
          className="flex flex-col gap-1 text-sm"
          aria-label={t("linesLabel")}
        >
          {p.lines.map((l) => (
            <li
              key={l.source_line_ext_id}
              className="flex flex-wrap justify-between gap-2"
            >
              <span className="break-words">
                {l.item.label ?? l.item.source_id ?? "–"}
                {" · "}
                {l.item.target_id
                  ? t("mappedTo", { id: l.item.target_id })
                  : t("notMapped")}
              </span>
              <span className="tabular-nums">
                {t("line", {
                  qty: trim(l.qty),
                  price: l.price_unit ?? "–",
                  subtotal: l.subtotal ?? "–",
                })}
              </span>
            </li>
          ))}
        </ul>
      ) : null}
      {asOf ? (
        <p className="text-xs text-muted-foreground">
          {t("asOf", { when: asOf })}
        </p>
      ) : null}
      {p.blocked_reasons.length ? (
        <Notice variant="warning" live={false} title={t("blockedTitle")}>
          <ul className="flex flex-col gap-1">
            {p.blocked_reasons.map((r) => (
              <li key={`${r.code}:${r.entity}:${r.source_id}`}>
                {word(t, "reason", r.code, {
                  entity: r.entity ? word(t, "entity", r.entity) : "",
                  id: r.source_id ?? "",
                })}
              </li>
            ))}
          </ul>
        </Notice>
      ) : null}
      {p.status === "draft" && handOff ? (
        <Notice variant="info" live={false} title={t("handOffTitle", { erp })}>
          {t("handOff", { erp })}
        </Notice>
      ) : null}
      {p.status === "draft" && !handOff && !p.gate.passed ? (
        <Notice variant="info" live={false} title={t("gateTitle", { erp })}>
          {t("gate", { erp })}
        </Notice>
      ) : null}
      {p.status === "draft" && p.gate.passed ? (
        <ConfirmDialog
          trigger={t("submit")}
          title={t("confirmTitle")}
          description={t("confirmText", {
            amount: p.amount,
            currency: p.currency_ref,
            to: entity(p.target_entity_id),
            erp,
          })}
          confirm={t("submit")}
          cancel={t("cancel")}
          destructive={false}
          busy={submitting}
          onConfirm={() => onSubmit(p)}
        />
      ) : null}
      {p.status === "pending_approval" ? (
        <Notice variant="info" live={false} title={t("waiting")} />
      ) : null}
      {p.result_ext_id ? (
        <p className="text-sm">
          {t("billCreated", { id: p.result_ext_id, erp })}
        </p>
      ) : null}
      {p.execution ? (
        <ExecutionStatus execution={p.execution as ExecutionView} t={tx} />
      ) : null}
    </li>
  )
}

/**
 * Intercompany bills (WF-13): one card per posted intercompany invoice with the draft bill Sayla
 * proposes in the other entity. Credit notes are listed, never mirrored; the bill stays a draft.
 * Intercompany orders (WF-16) reuse it with their own messages: one card per confirmed purchase
 * order with the draft sales order Sayla proposes in the seller entity. Display only: rules and
 * amounts live in the API.
 */
export function IcBillsScreen({
  s,
  t,
  tx,
  locale,
  entity,
  handOffErps = ["odoo", "office"],
  testId = "ic-bill",
}: {
  s: {
    pairs: Query<{ data: { id: string; label: string }[] }>
    status: IcStatus | null
    setStatus(s: IcStatus | null): void
    page: number
    setPage(p: number): void
    list: Query<{ data: IcProposalView[]; meta?: { last_page?: number } }>
    scanning: boolean
    submitting: string | null
    error: unknown
    done: "submitted" | "scanQueued" | null
    scan(pair: string): void
    submit(v: { id: string; target_entity_id: string; amount: string }): void
  }
  t: Translate
  /** `businessApprovals` messages for the execution panel. */
  tx: Translate
  locale: string
  /** Entity name for an id. */
  entity(id: string): string
  /** Targets Sayla never writes to (the person keys the document by hand). */
  handOffErps?: string[]
  /** `data-testid` of each card. */
  testId?: string
}) {
  const filterId = React.useId()
  const items = s.list.data?.data ?? []
  const pairs = s.pairs.data?.data ?? []
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-end gap-3">
        <div className="flex flex-col gap-1">
          <Label htmlFor={filterId}>{t("filter")}</Label>
          <select
            id={filterId}
            className="min-h-11 rounded-md border bg-background px-3"
            value={s.status ?? ""}
            onChange={(e) =>
              s.setStatus((e.target.value || null) as IcStatus | null)
            }
          >
            <option value="">{t("all")}</option>
            {IC_STATUSES.map((v) => (
              <option key={v} value={v}>
                {word(t, "status", v)}
              </option>
            ))}
          </select>
        </div>
        {pairs.map((p) => (
          <Button
            key={p.id}
            size="lg"
            variant="outline"
            className="min-h-11"
            focusableWhenDisabled
            disabled={s.scanning}
            aria-busy={s.scanning || undefined}
            onClick={() => s.scan(p.id)}
          >
            {pairs.length > 1 ? t("scanPair", { n: p.label }) : t("scan")}
          </Button>
        ))}
      </div>
      {s.done ? (
        <Notice variant="success" live title={t(`done.${s.done}`)} />
      ) : null}
      {s.error ? (
        <Notice variant="error" live title={icBillsErrorText(t, s.error)} />
      ) : null}
      {!pairs.length && !s.pairs.isPending ? (
        <Notice variant="info" live={false} title={t("noPair")} />
      ) : null}
      {s.list.isPending ? (
        <Skeleton className="h-40 w-full" />
      ) : s.list.isError ? (
        <Notice
          variant="error"
          live={false}
          title={icBillsErrorText(t, s.list.error)}
        >
          <Button
            variant="outline"
            className="min-h-11"
            onClick={() => s.list.refetch()}
          >
            {t("retry")}
          </Button>
        </Notice>
      ) : items.length ? (
        <>
          <ul className="flex flex-col gap-3" aria-label={t("listLabel")}>
            {items.map((p) => (
              <Proposal
                key={p.id}
                p={p}
                t={t}
                tx={tx}
                locale={locale}
                entity={entity}
                submitting={s.submitting === p.id}
                handOffErps={handOffErps}
                testId={testId}
                onSubmit={(v) =>
                  s.submit({
                    id: v.id,
                    target_entity_id: v.target_entity_id,
                    amount: v.amount,
                  })
                }
              />
            ))}
          </ul>
          {(s.list.data?.meta?.last_page ?? 1) > 1 ? (
            <Pager
              page={s.page}
              lastPage={s.list.data?.meta?.last_page ?? 1}
              summary={t("page", {
                page: String(s.page),
                last: String(s.list.data?.meta?.last_page ?? 1),
              })}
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
