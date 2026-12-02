"use client"

import * as React from "react"

import { Badge } from "../badge"
import { Button } from "../button"
import { EntityAge } from "../group/entity-age"
import { Input } from "../input"
import { Label } from "../label"
import { Notice } from "../notice"
import { Skeleton } from "../skeleton"
import type {
  CreditCurrencyView,
  CreditExposureView,
  CreditLimitView,
  CreditLineView,
  PartyView,
  Translate,
} from "./credit-exposure-types"
import { intercompanyErrorText as errorText } from "./intercompany"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
}

/** Minor units as decimal text (digits only, no arithmetic): 5000000, 2 → "50000.00". */
export function minorText(minor: number, decimals: number) {
  const digits = String(minor).padStart(decimals + 1, "0")
  return decimals === 0
    ? digits
    : `${digits.slice(0, -decimals)}.${digits.slice(-decimals)}`
}

/** Typed amount as minor units by moving digits (no float maths); null when not a plain amount. */
export function typedMinor(text: string, decimals: number) {
  const m = /^(\d+)(?:\.(\d*))?$/.exec(text.trim().replace(/[\s,_]/g, ""))
  if (!m || (m[2]?.length ?? 0) > decimals) return null
  const n = Number(`${m[1]}${(m[2] ?? "").padEnd(decimals, "0")}`)
  return Number.isSafeInteger(n) ? n : null
}

function overWord(
  t: Translate,
  c: { over: boolean | null; limit_minor: number | null }
) {
  if (c.limit_minor === null) return t("state.no_limit")
  if (c.over === true) return t("state.over")
  if (c.over === false) return t("state.within")
  return t("state.unknown")
}

/** What the credit screen needs from its hook (`useCreditExposureScreen`). */
export type CreditExposureState = {
  party: Query<{ data: PartyView }>
  limits: Query<{ data: CreditLimitView[] }>
  saving: boolean
  saved: boolean
  saveError: unknown
  save(rows: CreditLimitView[]): void
  detail: Query<{ data: CreditExposureView }>
  selected: string | null
  starting: boolean
  startError: unknown
  start(): void
}

type Row = { currency_ref: string; amount: string; decimals: string }

/** WF-17 (Office): one group customer's credit limit per currency and its exposure in every ERP. */
export function CreditExposureScreen({
  s,
  t,
  locale,
}: {
  s: CreditExposureState
  t: Translate
  locale: string
}) {
  if (s.party.isPending) return <Skeleton className="h-24 w-full" />
  if (s.party.isError)
    return <Notice variant="error" title={errorText(t, s.party.error)} />
  const party = s.party.data!.data
  const run = s.detail.data?.data
  return (
    <div className="flex flex-col gap-4">
      <h2 className="text-lg font-semibold break-words">{party.label}</h2>
      {s.limits.isPending ? (
        <Skeleton className="h-24 w-full" />
      ) : s.limits.isError ? (
        <Notice variant="error" title={errorText(t, s.limits.error)} />
      ) : (
        <Limits key={JSON.stringify(s.limits.data!.data)} s={s} t={t} />
      )}
      {party.links.some((l) => l.status === "confirmed") ? (
        <Button
          className="min-h-11 self-start"
          disabled={s.starting}
          onClick={() => s.start()}
        >
          {s.starting ? t("checking") : t("check")}
        </Button>
      ) : (
        <Notice variant="info" title={t("needConfirmed")} />
      )}
      {s.startError ? (
        <Notice variant="error" title={errorText(t, s.startError)} />
      ) : null}
      {s.selected && s.detail.isPending && <Skeleton className="h-40 w-full" />}
      {s.detail.isError && (
        <Notice variant="error" title={errorText(t, s.detail.error)} />
      )}
      {run && <RunView run={run} t={t} locale={locale} />}
      <p className="text-xs text-muted-foreground">{t("wording")}</p>
    </div>
  )
}

function Limits({ s, t }: { s: CreditExposureState; t: Translate }) {
  const [rows, setRows] = React.useState<Row[]>(() =>
    s.limits.data!.data.map((l) => ({
      currency_ref: l.currency_ref,
      amount: minorText(l.limit_minor, l.currency_decimals),
      decimals: String(l.currency_decimals),
    }))
  )
  const parsed = rows.map((r) => {
    const d = Number(r.decimals)
    const ok = Number.isInteger(d) && d >= 0 && d <= 6
    const minor = ok ? typedMinor(r.amount, d) : null
    return r.currency_ref.trim() && minor !== null
      ? {
          currency_ref: r.currency_ref.trim(),
          limit_minor: minor,
          currency_decimals: d,
        }
      : null
  })
  const valid = parsed.every((p) => p !== null)
  const set = (i: number, patch: Partial<Row>) =>
    setRows(rows.map((r, j) => (j === i ? { ...r, ...patch } : r)))
  return (
    <form
      className="flex flex-col gap-3 rounded-lg border p-3"
      aria-label={t("limits.title")}
      onSubmit={(e) => {
        e.preventDefault()
        if (valid) s.save(parsed as CreditLimitView[])
      }}
    >
      <h3 className="font-medium">{t("limits.title")}</h3>
      <p className="text-sm text-muted-foreground">{t("limits.intro")}</p>
      {rows.length === 0 && (
        <p className="text-sm text-muted-foreground">{t("limits.none")}</p>
      )}
      {rows.map((r, i) => (
        <div
          key={i}
          className="grid grid-cols-2 gap-2 sm:grid-cols-[1fr_2fr_1fr_auto] sm:items-end"
        >
          <div className="flex min-w-0 flex-col gap-1">
            <Label htmlFor={`cl-cur-${i}`}>{t("limits.currency")}</Label>
            <Input
              id={`cl-cur-${i}`}
              className="min-h-11"
              value={r.currency_ref}
              maxLength={64}
              onChange={(e) =>
                set(i, { currency_ref: e.target.value.toUpperCase() })
              }
            />
          </div>
          <div className="flex min-w-0 flex-col gap-1">
            <Label htmlFor={`cl-amt-${i}`}>{t("limits.amount")}</Label>
            <Input
              id={`cl-amt-${i}`}
              className="min-h-11"
              inputMode="decimal"
              value={r.amount}
              aria-invalid={parsed[i] === null}
              onChange={(e) => set(i, { amount: e.target.value })}
            />
          </div>
          <div className="flex min-w-0 flex-col gap-1">
            <Label htmlFor={`cl-dec-${i}`}>{t("limits.decimals")}</Label>
            <Input
              id={`cl-dec-${i}`}
              className="min-h-11"
              inputMode="numeric"
              value={r.decimals}
              onChange={(e) => set(i, { decimals: e.target.value })}
            />
          </div>
          <Button
            type="button"
            variant="outline"
            className="min-h-11"
            onClick={() => setRows(rows.filter((_, j) => j !== i))}
          >
            {t("limits.remove")}
          </Button>
        </div>
      ))}
      {!valid && <Notice variant="warning" title={t("limits.invalid")} />}
      {s.saveError ? (
        <Notice variant="error" title={errorText(t, s.saveError)} />
      ) : null}
      {s.saved && <Notice variant="success" title={t("limits.saved")} />}
      <div className="flex flex-wrap gap-2">
        <Button
          type="button"
          variant="outline"
          className="min-h-11"
          onClick={() =>
            setRows([...rows, { currency_ref: "", amount: "", decimals: "2" }])
          }
        >
          {t("limits.add")}
        </Button>
        <Button
          type="submit"
          className="min-h-11"
          disabled={!valid || s.saving}
        >
          {s.saving ? t("limits.saving") : t("limits.save")}
        </Button>
      </div>
    </form>
  )
}

function Currency({
  c,
  name,
  t,
}: {
  c: CreditCurrencyView
  name(id: string): string
  t: Translate
}) {
  return (
    <li className="flex flex-col gap-2 rounded-lg border p-3 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <span className="min-w-0 flex-1 font-medium break-words tabular-nums">
          {t("exposure", { amount: c.exposure, currency: c.currency_ref })}
          {c.limit_minor !== null
            ? ` · ${t("limit", { amount: minorText(c.limit_minor, c.decimals), currency: c.currency_ref })}`
            : ""}
        </span>
        <Badge
          variant={
            c.over ? "destructive" : c.over === false ? "secondary" : "outline"
          }
        >
          {overWord(t, c)}
        </Badge>
      </div>
      {c.entities.length > 0 && (
        <ul className="flex flex-col gap-1" aria-label={t("entities")}>
          {c.entities.map((e) => (
            <li key={e.entity_id} className="flex flex-wrap items-center gap-2">
              <span className="min-w-0 flex-1 break-words">
                {name(e.entity_id)}
              </span>
              <span className="tabular-nums">
                {t("open", {
                  invoices: e.open_invoices,
                  orders: e.open_orders,
                })}
              </span>
              {!e.fresh && <Badge variant="outline">{t("stale")}</Badge>}
              {e.erp_limit !== null && (
                <span className="text-muted-foreground">
                  {t("erpLimit", { amount: e.erp_limit })}
                </span>
              )}
            </li>
          ))}
        </ul>
      )}
    </li>
  )
}

function RunView({
  run,
  t,
  locale,
}: {
  run: CreditExposureView
  t: Translate
  locale: string
}) {
  const name = (id: string) =>
    run.sources.find((x) => x.entity_id === id)?.entity_label ?? id
  return (
    <section className="flex flex-col gap-3" aria-label={t("resultLabel")}>
      <EntityAge sources={run.sources} t={t} locale={locale} />
      {run.status === "running" && (
        <Notice variant="info" title={t("running")} />
      )}
      {run.per_currency.length === 0 && run.status !== "running" ? (
        <Notice variant="info" title={t("nothing")} />
      ) : (
        <ul className="flex flex-col gap-2" aria-label={t("perCurrency")}>
          {run.per_currency.map((c) => (
            <Currency key={c.currency_ref} c={c} name={name} t={t} />
          ))}
        </ul>
      )}
    </section>
  )
}

/** WF-08 dispatch credit line (informational; the approver decides). Texts `dispatch.credit.*`. */
export function DispatchCreditLine({
  credit,
  t,
}: {
  credit: CreditLineView | null
  t: Translate
}) {
  if (!credit || credit.state === "no_limit") return null
  const state = ["over", "within"].includes(credit.state)
    ? credit.state
    : "unknown"
  return (
    <Notice
      variant={state === "over" ? "warning" : "info"}
      title={t(`credit.${state}`)}
    >
      {credit.per_currency
        .filter((c) => c.limit_minor !== null)
        .map((c) => (
          <p key={c.currency_ref} className="tabular-nums">
            {t("credit.figures", {
              amount: c.exposure,
              limit: minorText(c.limit_minor!, c.decimals),
              currency: c.currency_ref,
            })}
          </p>
        ))}
    </Notice>
  )
}
