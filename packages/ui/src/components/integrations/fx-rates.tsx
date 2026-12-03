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
import { intercompanyErrorText as errorText } from "./intercompany"
import type {
  FxRatePairView,
  FxRatesRunView,
  FxRatesSummaryView,
  FxTolerancesInputView,
  FxToleranceView,
  Translate,
} from "./fx-rates-types"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
}

/** What the rate check screen needs from its hook (`useFxRatesScreen`). */
export type FxRatesState = {
  tolerances: Query<{ data: FxToleranceView[] }>
  saving: boolean
  saveError: unknown
  saved: boolean
  save(body: FxTolerancesInputView): void
  runs: Query<{ data: FxRatesSummaryView[] }>
  selected: string | null
  select(id: string): void
  detail: Query<{ data: FxRatesRunView }>
  starting: boolean
  startError: unknown
  start(rateDate: string): void
}

function word(t: Translate, group: string, code: string) {
  const key = `${group}.${code}`
  return t.has && !t.has(key) ? t(`${group}.unknown`) : t(key)
}

/** A plain `YYYY-MM-DD` as a local date, never shifted by time zone. */
function dayText(locale: string, iso: string) {
  return new Intl.DateTimeFormat(locale, {
    dateStyle: "medium",
    timeZone: "UTC",
  }).format(new Date(`${iso}T00:00:00Z`))
}

function lastDayOfPreviousMonth() {
  const d = new Date()
  d.setDate(0)
  return d.toISOString().slice(0, 10)
}

/** WF-21 (Office): do our ERPs use the same exchange rate per pair on one date? */
export function FxRatesScreen({
  s,
  t,
  locale,
}: {
  s: FxRatesState
  t: Translate
  locale: string
}) {
  const [date, setDate] = React.useState(lastDayOfPreviousMonth)
  const run = s.detail.data?.data
  const runs = s.runs.data?.data ?? []
  const busy = s.starting || run?.status === "running"
  return (
    <div className="flex flex-col gap-4">
      <form
        className="flex flex-col gap-2 rounded-lg border p-3 sm:flex-row sm:items-end"
        onSubmit={(e) => {
          e.preventDefault()
          s.start(date)
        }}
      >
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <p className="text-sm text-muted-foreground">{t("hint")}</p>
          <Label htmlFor="fx-date">{t("rateDate")}</Label>
          <Input
            id="fx-date"
            type="date"
            className="min-h-11 sm:max-w-48"
            value={date}
            onChange={(e) => setDate(e.target.value)}
          />
        </div>
        <Button
          type="submit"
          className="min-h-11"
          focusableWhenDisabled
          disabled={busy || !date}
          aria-busy={busy || undefined}
        >
          {s.starting ? t("checking") : t("check")}
        </Button>
      </form>
      {s.startError ? (
        <Notice variant="error" live title={errorText(t, s.startError)} />
      ) : null}
      {s.runs.isPending ? (
        <Skeleton className="h-24 w-full" />
      ) : s.runs.isError ? (
        <Notice variant="error" title={errorText(t, s.runs.error)} />
      ) : runs.length === 0 ? (
        <EmptyState title={t("empty.title")} description={t("empty.body")} />
      ) : (
        <div className="flex flex-wrap gap-2" aria-label={t("history")}>
          {runs.slice(0, 6).map((r) => (
            <Button
              key={r.group_run_id}
              variant={r.group_run_id === s.selected ? "default" : "outline"}
              size="sm"
              className="min-h-11"
              onClick={() => s.select(r.group_run_id)}
            >
              {dayText(locale, r.rate_date)}
            </Button>
          ))}
        </div>
      )}
      {s.selected && s.detail.isPending && <Skeleton className="h-40 w-full" />}
      {s.detail.isError && (
        <Notice variant="error" title={errorText(t, s.detail.error)} />
      )}
      {run && <RunView run={run} t={t} locale={locale} />}
      <Tolerances s={s} t={t} />
      <p className="text-xs text-muted-foreground">{t("wording")}</p>
    </div>
  )
}

function RunView({
  run,
  t,
  locale,
}: {
  run: FxRatesRunView
  t: Translate
  locale: string
}) {
  const name = (id: string) =>
    run.sources.find((x) => x.entity_id === id)?.entity_label ?? id
  const differs = run.pairs.filter((p) => p.state === "differs").length
  return (
    <section className="flex flex-col gap-3" aria-label={t("resultLabel")}>
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="min-w-0 font-semibold break-words">
          {t("resultFor", { date: dayText(locale, run.rate_date) })}
        </h2>
        <Badge variant={run.status === "failed" ? "destructive" : "outline"}>
          {word(t, "status", run.status)}
        </Badge>
      </div>
      <EntityAge sources={run.sources} t={t} locale={locale} />
      {run.status === "running" ? (
        <Notice variant="info" title={t("running")} />
      ) : differs > 0 ? (
        <Notice variant="warning" title={t("differs", { n: String(differs) })}>
          {t("noChange")}
        </Notice>
      ) : run.pairs.length === 0 && run.status !== "failed" ? (
        <Notice variant="info" title={t("noRates")} />
      ) : run.status !== "failed" ? (
        <Notice variant="success" title={t("clean")} />
      ) : null}
      {run.pairs.length > 0 && (
        <ul className="flex flex-col gap-2" aria-label={t("pairs")}>
          {run.pairs.map((p) => (
            <Pair
              key={`${p.base_ref}/${p.quote_ref}`}
              p={p}
              t={t}
              name={name}
            />
          ))}
        </ul>
      )}
    </section>
  )
}

function Pair({
  p,
  t,
  name,
}: {
  p: FxRatePairView
  t: Translate
  name: (id: string) => string
}) {
  return (
    <li className="flex flex-col gap-2 rounded-lg border p-3 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <span className="min-w-0 flex-1 font-medium break-words">
          {t("pairLabel", { base: p.base_ref, quote: p.quote_ref })}
        </span>
        <Badge variant={p.state === "differs" ? "destructive" : "outline"}>
          {word(t, "state", p.state)}
        </Badge>
        {p.case_id && p.state === "differs" && (
          <Badge variant="outline">{t("caseOpen")}</Badge>
        )}
      </div>
      {p.spread_pct !== null && (
        // exact figures as the API computed them (rates keep every digit the ERP stores)
        <span className="text-muted-foreground" data-raw>
          {t("spread", { pct: p.spread_pct })}
        </span>
      )}
      <ul className="flex flex-col gap-1">
        {p.rates.map((r) => (
          <li
            key={r.entity_id}
            className="flex flex-wrap gap-x-2 break-words text-muted-foreground"
          >
            <span className="font-medium text-foreground">
              {name(r.entity_id)}
            </span>
            {r.rate === null ? (
              <span>{t("missingRate")}</span>
            ) : (
              <span data-raw>{r.rate}</span>
            )}
          </li>
        ))}
      </ul>
    </li>
  )
}

function Tolerances({ s, t }: { s: FxRatesState; t: Translate }) {
  const server = s.tolerances.data?.data
  const [draft, setDraft] = React.useState<FxToleranceView[] | null>(
    server ?? null
  )
  // a fresh server copy (after load or save) resets the draft, during render
  const [seen, setSeen] = React.useState(server)
  if (server !== seen) {
    setSeen(server)
    setDraft(server ?? null)
  }
  const edit = (i: number, k: keyof FxToleranceView, v: string) =>
    setDraft((d) => d && d.map((x, j) => (j === i ? { ...x, [k]: v } : x)))
  return (
    <section className="flex flex-col gap-3" aria-label={t("tol.title")}>
      <h2 className="font-semibold">{t("tol.title")}</h2>
      <p className="text-sm text-muted-foreground">{t("tol.intro")}</p>
      {s.tolerances.isPending ? (
        <Skeleton className="h-16 w-full" />
      ) : s.tolerances.isError ? (
        <Notice variant="error" title={errorText(t, s.tolerances.error)} />
      ) : !draft ? null : (
        <form
          className="flex flex-col gap-3"
          onSubmit={(e) => {
            e.preventDefault()
            s.save({ tolerances: draft })
          }}
        >
          {draft.map((r, i) => (
            <fieldset
              key={i}
              className="grid gap-2 rounded-lg border p-3 sm:grid-cols-4 sm:items-end"
            >
              {(
                [
                  ["base_ref", t("tol.base")],
                  ["quote_ref", t("tol.quote")],
                  ["tolerance_pct", t("tol.pct")],
                ] as const
              ).map(([k, label]) => (
                <div key={k} className="flex min-w-0 flex-col gap-1">
                  <Label htmlFor={`tol-${k}-${i}`}>{label}</Label>
                  <Input
                    id={`tol-${k}-${i}`}
                    className="min-h-11"
                    inputMode={k === "tolerance_pct" ? "decimal" : undefined}
                    value={r[k]}
                    onChange={(e) => edit(i, k, e.target.value)}
                  />
                </div>
              ))}
              <Button
                type="button"
                variant="outline"
                className="min-h-11"
                onClick={() =>
                  setDraft((d) => d && d.filter((_, j) => j !== i))
                }
              >
                {t("tol.remove")}
              </Button>
            </fieldset>
          ))}
          <Button
            type="button"
            variant="outline"
            className="min-h-11 self-start"
            onClick={() =>
              setDraft((d) => [
                ...(d ?? []),
                { base_ref: "", quote_ref: "", tolerance_pct: "0" },
              ])
            }
          >
            {t("tol.add")}
          </Button>
          {s.saveError ? (
            <Notice variant="error" live title={errorText(t, s.saveError)} />
          ) : s.saved ? (
            <Notice variant="success" live title={t("tol.saved")} />
          ) : null}
          <Button
            type="submit"
            className="min-h-11 self-start"
            focusableWhenDisabled
            disabled={s.saving}
            aria-busy={s.saving || undefined}
          >
            {s.saving ? t("tol.saving") : t("tol.save")}
          </Button>
        </form>
      )}
    </section>
  )
}
