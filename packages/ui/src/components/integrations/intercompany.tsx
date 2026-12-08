"use client"

import * as React from "react"

import { Badge } from "../badge"
import { Button } from "../button"
import { EmptyState } from "../empty-state"
import { EntityAge } from "../group/entity-age"
import { Input } from "../input"
import { Label } from "../label"
import { Notice } from "../notice"
import { Skeleton } from "../skeleton"
import type {
  EntityView,
  IcReconLineView,
  IcReconRunView,
  IcReconSummaryView,
  Translate,
} from "./intercompany-types"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
}

/** What the intercompany screen needs from its hook (`useIntercompanyScreen`). */
export type IntercompanyState = {
  entities: Query<{ data: EntityView[] }>
  runs: Query<{ data: IcReconSummaryView[] }>
  selected: string | null
  select(id: string): void
  detail: Query<{ data: IcReconRunView }>
  starting: boolean
  startError: unknown
  start(entity: string, counterparty: string, periodEnd: string): void
}

/** API failure as a sentence; raw codes never reach the screen. */
export function intercompanyErrorText(t: Translate, error: unknown) {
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

function word(t: Translate, group: string, code: string) {
  const key = `${group}.${code}`
  return t.has && !t.has(key) ? t(`${group}.unknown`) : t(key)
}

function lastDayOfPreviousMonth() {
  const d = new Date()
  d.setDate(0)
  return d.toISOString().slice(0, 10)
}

const OPEN = ["unmatched", "currency_differs", "unverifiable"]

/** A plain `YYYY-MM-DD` as a local date, never shifted by time zone. */
function dayText(locale: string, iso: string) {
  return new Intl.DateTimeFormat(locale, {
    dateStyle: "medium",
    timeZone: "UTC",
  }).format(new Date(`${iso}T00:00:00Z`))
}

/** WF-09 (Office): do two entities agree on their intercompany balance? */
export function IntercompanyScreen({
  s,
  t,
  locale,
  setupHref = "/settings/integrations/entities",
}: {
  s: IntercompanyState
  t: Translate
  locale: string
  /** Where group entities are set up (Office); `null` hides the link (no Office address known). */
  setupHref?: string | null
}) {
  const entities = (s.entities.data?.data ?? []).filter(
    (e) => e.status === "active"
  )
  const name = (id: string) =>
    s.entities.data?.data.find((e) => e.id === id)?.legal_name ?? id
  const [pickA, setA] = React.useState("")
  const [pickB, setB] = React.useState("")
  const [end, setEnd] = React.useState(lastDayOfPreviousMonth)
  // Until a person picks, the first two active entities are proposed.
  const a = pickA || entities[0]?.id || ""
  const b = pickB || entities[1]?.id || ""
  if (s.entities.isPending) return <Skeleton className="h-24 w-full" />
  if (s.entities.isError)
    return (
      <Notice
        variant="error"
        title={intercompanyErrorText(t, s.entities.error)}
      />
    )
  if (entities.length < 2)
    return (
      <EmptyState
        title={t("empty.title")}
        description={t("empty.body")}
        action={
          setupHref ? (
            <a
              className="inline-flex min-h-11 items-center underline"
              href={setupHref}
            >
              {t("empty.action")}
            </a>
          ) : undefined
        }
      />
    )
  const pick = (
    id: string,
    value: string,
    set: (v: string) => void,
    label: string
  ) => (
    <div className="flex min-w-0 flex-col gap-1">
      <Label htmlFor={id}>{label}</Label>
      <select
        id={id}
        value={value}
        onChange={(e) => set(e.target.value)}
        className="min-h-11 rounded-md border bg-background px-3"
      >
        {entities.map((e) => (
          <option key={e.id} value={e.id}>
            {e.legal_name}
          </option>
        ))}
      </select>
    </div>
  )
  const run = s.detail.data?.data
  return (
    <div className="flex flex-col gap-4">
      <form
        className="grid gap-3 rounded-lg border p-3 sm:grid-cols-4 sm:items-end"
        onSubmit={(e) => {
          e.preventDefault()
          s.start(a, b, end)
        }}
      >
        {pick("ic-a", a, setA, t("form.entity"))}
        {pick("ic-b", b, setB, t("form.counterparty"))}
        <div className="flex min-w-0 flex-col gap-1">
          <Label htmlFor="ic-end">{t("form.periodEnd")}</Label>
          <Input
            id="ic-end"
            type="date"
            className="min-h-11"
            value={end}
            onChange={(e) => setEnd(e.target.value)}
          />
        </div>
        <Button
          type="submit"
          className="min-h-11"
          disabled={s.starting || !a || !b || a === b}
        >
          {s.starting ? t("form.checking") : t("form.check")}
        </Button>
      </form>
      {s.startError ? (
        <Notice
          variant="error"
          title={intercompanyErrorText(t, s.startError)}
        />
      ) : null}
      <p className="text-sm text-muted-foreground">
        {t("hint")}{" "}
        {setupHref ? (
          <a
            className="inline-flex min-h-11 items-center underline"
            href={setupHref}
          >
            {t("setupLink")}
          </a>
        ) : null}
      </p>
      {(s.runs.data?.data.length ?? 0) > 0 && (
        <div className="flex flex-wrap gap-2" aria-label={t("history")}>
          {s.runs.data!.data.slice(0, 6).map((r) => (
            <Button
              key={r.group_run_id}
              variant={r.group_run_id === s.selected ? "default" : "outline"}
              size="sm"
              className="min-h-11"
              onClick={() => s.select(r.group_run_id)}
            >
              {name(r.entity_id)} ↔ {name(r.counterparty_entity_id)} ·{" "}
              {dayText(locale, r.period_end)}
            </Button>
          ))}
        </div>
      )}
      {s.selected && s.detail.isPending && <Skeleton className="h-40 w-full" />}
      {s.detail.isError && (
        <Notice
          variant="error"
          title={intercompanyErrorText(t, s.detail.error)}
        />
      )}
      {run && <RunView run={run} t={t} locale={locale} name={name} />}
    </div>
  )
}

function RunView({
  run,
  t,
  locale,
  name,
}: {
  run: IcReconRunView
  t: Translate
  locale: string
  name: (id: string) => string
}) {
  const open =
    run.counts.unmatched + run.counts.currency_differs + run.counts.unverifiable
  return (
    <section className="flex flex-col gap-3" aria-label={t("resultLabel")}>
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="min-w-0 font-semibold break-words">
          {name(run.entity_id)} ↔ {name(run.counterparty_entity_id)} ·{" "}
          {dayText(locale, run.period_end)}
        </h2>
        <Badge variant={run.status === "failed" ? "destructive" : "outline"}>
          {word(t, "status", run.status)}
        </Badge>
      </div>
      <EntityAge sources={run.sources} t={t} locale={locale} />
      {run.status === "running" ? (
        <Notice variant="info" title={t("running")} />
      ) : open === 0 && run.status === "succeeded" ? (
        <Notice variant="success" title={t("agree")} />
      ) : open > 0 ? (
        <Notice
          variant="warning"
          title={t("differences", { n: String(open) })}
        />
      ) : null}
      {run.net.length > 0 && (
        <div className="overflow-x-auto">
          <table className="w-full text-sm">
            <thead>
              <tr className="text-left">
                <th className="p-2">{t("net.currency")}</th>
                <th className="p-2 text-right">{name(run.entity_id)}</th>
                <th className="p-2 text-right">
                  {name(run.counterparty_entity_id)}
                </th>
                <th className="p-2 text-right">{t("net.difference")}</th>
              </tr>
            </thead>
            <tbody>
              {run.net.map((n) => (
                <tr key={n.currency_ref} className="border-t">
                  <td className="p-2">{n.currency_ref}</td>
                  <td className="p-2 text-right tabular-nums">{n.side_a}</td>
                  <td className="p-2 text-right tabular-nums">{n.side_b}</td>
                  <td className="p-2 text-right font-medium tabular-nums">
                    {n.difference}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <div className="flex flex-wrap gap-2">
        {(Object.keys(run.counts) as (keyof IcReconRunView["counts"])[]).map(
          (k) => (
            <Badge
              key={k}
              variant={
                OPEN.includes(k) && run.counts[k] > 0
                  ? "destructive"
                  : "secondary"
              }
            >
              {word(t, "result", k)}: {run.counts[k]}
            </Badge>
          )
        )}
      </div>
      <ul className="flex flex-col gap-2">
        {run.lines.map((l) => (
          <LineRow
            key={l.record_id}
            l={l}
            t={t}
            locale={locale}
            name={name(
              l.side === "a" ? run.entity_id : run.counterparty_entity_id
            )}
          />
        ))}
      </ul>
      <p className="text-xs text-muted-foreground">{t("wording")}</p>
    </section>
  )
}

function LineRow({
  l,
  t,
  locale,
  name,
}: {
  l: IcReconLineView
  t: Translate
  locale: string
  name: string
}) {
  return (
    <li className="flex flex-col gap-1 rounded-lg border p-3 text-sm sm:flex-row sm:items-center sm:gap-3">
      <span className="min-w-0 flex-1 break-words">
        <span className="font-medium">{name}</span> ·{" "}
        {l.label ?? l.ref ?? l.ext_id}
        {l.doc_date ? ` · ${dayText(locale, l.doc_date)}` : ""}
      </span>
      <span className="tabular-nums">
        {l.amount} {l.currency_ref}
      </span>
      <Badge variant={OPEN.includes(l.result) ? "destructive" : "secondary"}>
        {word(t, "result", l.result)}
      </Badge>
      {l.case_id && (
        <span className="text-xs text-muted-foreground">{t("caseOpen")}</span>
      )}
    </li>
  )
}
