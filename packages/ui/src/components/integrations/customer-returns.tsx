"use client"

import * as React from "react"

import { Badge } from "../badge"
import { Button } from "../button"
import { ConfirmDialog } from "../confirm-dialog"
import { EmptyState } from "../empty-state"
import { Input } from "../input"
import { Label } from "../label"
import { Notice } from "../notice"
import { Pager } from "../pager"
import { Skeleton } from "../skeleton"
import type {
  ReturnEntityView,
  ReturnProposalView,
  ReturnStepView,
  Translate,
} from "./customer-returns-types"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
}

/** A code as text from `customerReturns.<group>.<code>`; unknown codes read as `unknown`. */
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
export function customerReturnErrorText(t: Translate, error: unknown) {
  const r = (
    error as {
      response?: {
        status?: number
        data?: {
          message?: string
          code?: string
          errors?: Record<string, string[]>
        }
      }
    } | null
  )?.response
  if (r?.data?.code === "proposal_state_changed") return t("error.changed")
  const field = r?.data?.errors && Object.values(r.data.errors)[0]?.[0]
  if (r?.status === 422 && field) return field
  if (r?.status === 422 && r.data?.message) return r.data.message
  if (r?.status === 404) return t("error.notFound")
  if (r?.status === 403) return t("error.forbidden")
  return t("error.unknown")
}

function tone(
  status: string
): "default" | "secondary" | "destructive" | "outline" {
  if (status === "blocked" || status === "failed" || status === "skipped")
    return "destructive"
  if (status === "done" || status === "linked") return "secondary"
  if (status === "draft" || status === "pending_approval") return "default"
  return "outline"
}

const erp = (t: Translate, provider: string) => word(t, "provider", provider)

function Step({ x, t }: { x: ReturnStepView; t: Translate }) {
  const open = x.status === "pending" || x.status === "waiting"
  return (
    <li
      className="flex flex-col gap-1 rounded-md border p-3"
      data-testid="return-step"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="min-w-0 font-medium break-words">
          {word(t, "step", x.step)} · {x.entity_label} · {erp(t, x.provider)}
        </span>
        <Badge variant={tone(x.status)}>
          {word(t, "stepStatus", x.status)}
        </Badge>
      </div>
      {x.status === "waiting" ? (
        <p className="text-sm text-muted-foreground">{t("waitsForGoods")}</p>
      ) : null}
      {x.status === "skipped" ? (
        <p className="text-sm">{t("noGoods")}</p>
      ) : null}
      {open && !x.gate.passed ? (
        <p className="text-sm text-muted-foreground">
          {t("gate", { erp: erp(t, x.provider) })}
        </p>
      ) : null}
      {x.execution?.error_message &&
      (x.status === "failed" || x.status === "executing") ? (
        <p className="text-sm break-words">{x.execution.error_message}</p>
      ) : null}
    </li>
  )
}

function Proposal({
  p,
  t,
  busy,
  onSubmit,
  approvalsHref,
}: {
  p: ReturnProposalView
  t: Translate
  busy: boolean
  onSubmit(id: string, entities: string[]): void
  approvalsHref?: string
}) {
  const id = React.useId()
  return (
    <li
      className="flex flex-col gap-3 rounded-lg border p-4"
      data-testid="return-proposal"
      aria-labelledby={`${id}-title`}
    >
      <div className="flex flex-wrap items-start justify-between gap-2">
        <h3 id={`${id}-title`} className="min-w-0 font-medium break-words">
          {t("cardTitle", { invoice: p.invoice_label })}
        </h3>
        <Badge variant={tone(p.status)}>{word(t, "status", p.status)}</Badge>
      </div>
      <p className="text-sm break-words text-muted-foreground">
        {t("route", { sale: p.sale_entity_label, stock: p.stock_entity_label })}
      </p>
      <ul className="flex flex-col gap-1 text-sm" aria-label={t("lines")}>
        {p.lines.map((l) => (
          <li
            key={l.invoice_line_ext_id}
            className="flex flex-wrap justify-between gap-2"
          >
            <span className="min-w-0 break-words">
              {t("line", {
                item: l.item.label ?? t("itemUnnamed"),
                qty: l.qty,
                invoiced: l.invoiced_qty ?? l.qty,
              })}
            </span>
            <span className="tabular-nums">
              {t("money", { amount: l.amount, currency: p.currency_ref })}
            </span>
          </li>
        ))}
      </ul>
      <p className="font-medium tabular-nums">
        {t("credit", { amount: p.amount, currency: p.currency_ref })}
      </p>
      {[...new Set(p.blocked_reasons.map((r) => r.code))].map((code) => (
        <p key={code} className="text-sm">
          {word(t, "reason", code)}
        </p>
      ))}
      <ul className="flex flex-col gap-2" aria-label={t("steps")}>
        {p.steps.map((x) => (
          <Step key={x.step} x={x} t={t} />
        ))}
      </ul>
      {p.status === "draft" ? (
        <ConfirmDialog
          trigger={t("submit")}
          title={t("confirmTitle", { invoice: p.invoice_label })}
          description={t("confirmBody", {
            stock: p.stock_entity_label,
            sale: p.sale_entity_label,
            amount: p.amount,
            currency: p.currency_ref,
          })}
          confirm={t("confirm")}
          cancel={t("cancel")}
          destructive={false}
          busy={busy}
          onConfirm={() =>
            onSubmit(p.id, [p.stock_entity_id, p.sale_entity_id])
          }
        />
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
    </li>
  )
}

type Row = { ref: string; qty: string }

/**
 * Customer returns (WF-22): one form for a return from an invoice, the draft Sayla builds from
 * the invoice, one approval, then the return receipt and (once the goods are in) the credit note.
 * Display and collect only: quantities, amounts and rules live in the API.
 */
export function CustomerReturnsScreen({
  s,
  t,
  approvalsHref,
}: {
  s: {
    entities: Query<{ data: ReturnEntityView[] }>
    list: Query<{
      data: ReturnProposalView[]
      meta?: { last_page?: number; total?: number }
    }>
    page: number
    setPage(p: number): void
    creating: boolean
    submitting: boolean
    error: unknown
    done: "created" | "submitted" | null
    create(v: {
      sale_entity_id: string
      stock_entity_id: string
      invoice_ext_id: string
      lines: { invoice_line_ext_id: string; qty: string }[]
    }): void
    submit(id: string, entities: string[]): void
  }
  t: Translate
  approvalsHref?: string
}) {
  const id = React.useId()
  const [sale, setSale] = React.useState("")
  const [stock, setStock] = React.useState("")
  const [invoice, setInvoice] = React.useState("")
  const [rows, setRows] = React.useState<Row[]>([{ ref: "", qty: "" }])
  const entities = (s.entities.data?.data ?? []).filter(
    (e) => e.status === "active"
  )
  const items = s.list.data?.data ?? []
  const lastPage = s.list.data?.meta?.last_page ?? 1
  const filled = rows.filter((r) => r.ref.trim() && r.qty.trim())
  const ready =
    sale && stock && sale !== stock && invoice.trim() && filled.length > 0
  const set = (i: number, patch: Partial<Row>) =>
    setRows((rs) => rs.map((r, n) => (n === i ? { ...r, ...patch } : r)))
  const pick = (
    key: string,
    label: string,
    value: string,
    onChange: (v: string) => void
  ) => (
    <div className="flex flex-col gap-1">
      <Label htmlFor={`${id}-${key}`}>{label}</Label>
      <select
        id={`${id}-${key}`}
        className="min-h-11 rounded-md border bg-background px-3"
        value={value}
        onChange={(e) => onChange(e.target.value)}
      >
        <option value="">{t("choose")}</option>
        {entities.map((e) => (
          <option key={e.id} value={e.id}>
            {e.legal_name} · {erp(t, e.provider)}
          </option>
        ))}
      </select>
    </div>
  )
  return (
    <div className="flex flex-col gap-4">
      <Notice variant="info" live={false} title={t("wording")}>
        {t("order")}
      </Notice>
      <form
        aria-label={t("formLabel")}
        className="flex flex-col gap-3 rounded-lg border p-4"
        onSubmit={(e) => {
          e.preventDefault()
          if (!ready || s.creating) return
          s.create({
            sale_entity_id: sale,
            stock_entity_id: stock,
            invoice_ext_id: invoice.trim(),
            lines: filled.map((r) => ({
              invoice_line_ext_id: r.ref.trim(),
              qty: r.qty.trim(),
            })),
          })
        }}
      >
        {s.entities.isPending ? (
          <Skeleton className="h-11" />
        ) : entities.length > 1 ? (
          <div className="grid gap-3 sm:grid-cols-3">
            {pick("sale", t("sale"), sale, setSale)}
            {pick("stock", t("stock"), stock, setStock)}
            <div className="flex flex-col gap-1">
              <Label htmlFor={`${id}-invoice`}>{t("invoice")}</Label>
              <Input
                id={`${id}-invoice`}
                value={invoice}
                onChange={(e) => setInvoice(e.target.value)}
              />
            </div>
          </div>
        ) : (
          <p className="text-sm text-muted-foreground">{t("noEntities")}</p>
        )}
        <fieldset className="flex flex-col gap-2">
          <legend className="text-sm font-medium">{t("returned")}</legend>
          {rows.map((r, i) => (
            <div key={i} className="grid grid-cols-[1fr_6rem] gap-2">
              <Input
                aria-label={t("itemLabel", { n: i + 1 })}
                placeholder={t("itemHint")}
                value={r.ref}
                onChange={(e) => set(i, { ref: e.target.value })}
              />
              <Input
                aria-label={t("qtyLabel", { n: i + 1 })}
                placeholder={t("qtyHint")}
                inputMode="decimal"
                value={r.qty}
                onChange={(e) => set(i, { qty: e.target.value })}
              />
            </div>
          ))}
          <Button
            type="button"
            variant="outline"
            size="lg"
            className="min-h-11 self-start"
            onClick={() => setRows((rs) => [...rs, { ref: "", qty: "" }])}
          >
            {t("addLine")}
          </Button>
        </fieldset>
        <Button
          type="submit"
          size="lg"
          className="min-h-11 self-start px-5"
          focusableWhenDisabled
          disabled={!ready || s.creating}
          aria-busy={s.creating || undefined}
        >
          {s.creating ? t("checking") : t("create")}
        </Button>
      </form>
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
            title={customerReturnErrorText(t, s.error)}
          />
        </div>
      ) : null}
      <h2 className="text-lg font-semibold">{t("listTitle")}</h2>
      {s.list.isPending ? (
        <div className="flex flex-col gap-2" aria-label={t("loading")}>
          <Skeleton className="h-32" />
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
          {customerReturnErrorText(t, s.list.error)}
        </Notice>
      ) : items.length ? (
        <>
          <ul className="flex flex-col gap-3" aria-label={t("listLabel")}>
            {items.map((p) => (
              <Proposal
                key={p.id}
                p={p}
                t={t}
                busy={s.submitting}
                onSubmit={s.submit}
                approvalsHref={approvalsHref}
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
