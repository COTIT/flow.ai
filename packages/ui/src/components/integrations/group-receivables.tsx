"use client"

import { Badge } from "../badge"
import { Button } from "../button"
import { EntityAge } from "../group/entity-age"
import { Notice } from "../notice"
import { Skeleton } from "../skeleton"
import type {
  GroupArCurrencyView,
  GroupArMatchView,
  GroupArRunView,
  GroupArStatementView,
  Translate,
} from "./group-receivables-types"
import { intercompanyErrorText as errorText } from "./intercompany"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
}

/** What the check screen needs from its hook (`useGroupArScreen`). */
export type GroupArState = {
  detail: Query<{ data: GroupArRunView }>
  selected: string | null
  starting: boolean
  startError: unknown
  start(): void
}

/** What the statement screen needs from its hook (`useGroupStatementScreen`). */
export type GroupStatementState = GroupArState & {
  statement: Query<{ data: GroupArStatementView }>
}

const BUCKETS = ["0-30", "31-60", "61-90", "91+"] as const

/** A plain `YYYY-MM-DD` as a local date, never shifted by time zone. */
function day(locale: string, iso: string) {
  return new Intl.DateTimeFormat(locale, {
    dateStyle: "medium",
    timeZone: "UTC",
  }).format(new Date(`${iso}T00:00:00Z`))
}

function Running({ run, t }: { run?: GroupArRunView; t: Translate }) {
  return run?.status === "running" ? (
    <Notice variant="info" title={t("running")} />
  ) : null
}

function Match({
  m,
  name,
  t,
}: {
  m: GroupArMatchView
  name(id: string): string
  t: Translate
}) {
  const inv = m.invoices[0]
  return (
    <li className="flex flex-col gap-1 rounded-lg border p-3 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <span className="min-w-0 flex-1 font-medium break-words">
          {m.party_label}
        </span>
        <Badge variant={m.state === "single" ? "destructive" : "outline"}>
          {m.state === "single"
            ? m.case_id
              ? t("caseOpen")
              : t("single")
            : t("ambiguous")}
        </Badge>
      </div>
      <p className="break-words tabular-nums">
        {t("payment", {
          label: m.payment.label,
          amount: m.payment.unapplied,
          currency: m.payment.currency_ref,
          entity: name(m.payment.entity_id),
        })}
      </p>
      {m.state === "single" && inv ? (
        <p className="break-words">
          {t("probably", { entity: name(inv.entity_id), label: inv.label })}
        </p>
      ) : (
        <ul className="flex flex-col gap-1" aria-label={t("candidates")}>
          {m.invoices.map((i) => (
            <li key={i.record_id} className="break-words">
              {t("candidate", { entity: name(i.entity_id), label: i.label })}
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
  run: GroupArRunView
  t: Translate
  locale: string
}) {
  const name = (id: string) =>
    run.sources.find((x) => x.entity_id === id)?.entity_label ?? id
  return (
    <section className="flex flex-col gap-3" aria-label={t("resultLabel")}>
      <EntityAge sources={run.sources} t={t} locale={locale} />
      <Running run={run} t={t} />
      {run.unapplied_label && (
        <p className="text-xs text-muted-foreground">{t("unappliedLabel")}</p>
      )}
      {run.matches.length === 0 && run.status !== "running" ? (
        <Notice variant="success" title={t("noMatches")} />
      ) : (
        <ul className="flex flex-col gap-2" aria-label={t("matches")}>
          {run.matches.map((m) => (
            <Match key={m.payment.record_id} m={m} name={name} t={t} />
          ))}
        </ul>
      )}
    </section>
  )
}

/** WF-20 (Office): payments one entity received that probably belong to another's invoice. */
export function GroupArScreen({
  s,
  t,
  locale,
}: {
  s: GroupArState
  t: Translate
  locale: string
}) {
  const run = s.detail.data?.data
  return (
    <div className="flex flex-col gap-3">
      <Button
        className="min-h-11 self-start"
        disabled={s.starting}
        onClick={() => s.start()}
      >
        {s.starting ? t("checking") : t("check")}
      </Button>
      {s.startError ? (
        <Notice variant="error" title={errorText(t, s.startError)} />
      ) : null}
      {s.selected && s.detail.isPending && <Skeleton className="h-32 w-full" />}
      {s.detail.isError && (
        <Notice variant="error" title={errorText(t, s.detail.error)} />
      )}
      {run && <RunView run={run} t={t} locale={locale} />}
      <p className="text-xs text-muted-foreground">{t("wording")}</p>
    </div>
  )
}

function Currency({
  c,
  name,
  t,
  locale,
}: {
  c: GroupArCurrencyView
  name(id: string): string
  t: Translate
  locale: string
}) {
  return (
    <li className="flex flex-col gap-3 rounded-lg border p-3 text-sm">
      <span className="font-medium break-words tabular-nums">
        {t("total", { amount: c.total, currency: c.currency_ref })}
      </span>
      <dl className="grid grid-cols-2 gap-2 sm:grid-cols-4">
        {BUCKETS.map((b) => (
          <div
            key={b}
            className="flex min-w-0 flex-col rounded-md bg-muted p-2"
          >
            <dt className="text-xs text-muted-foreground">
              {t(`bucket.${b}`)}
            </dt>
            <dd className="break-words tabular-nums">{c.buckets[b]}</dd>
          </div>
        ))}
      </dl>
      <ul className="flex flex-col gap-1" aria-label={t("items")}>
        {c.items.map((i) => (
          <li
            key={`${i.entity_id}:${i.ext_id}`}
            className="flex flex-wrap items-center gap-x-2 gap-y-1"
          >
            <span className="min-w-0 flex-1 break-words">
              {name(i.entity_id)} · {i.label}
            </span>
            <span className="text-muted-foreground">
              {i.due_date
                ? t("due", { date: day(locale, i.due_date) })
                : i.doc_date
                  ? t("dated", { date: day(locale, i.doc_date) })
                  : null}
            </span>
            <span className="tabular-nums">{i.open}</span>
            {i.days > 0 && (
              <Badge variant="outline">
                {t("daysPast", { days: String(i.days) })}
              </Badge>
            )}
          </li>
        ))}
      </ul>
    </li>
  )
}

/** WF-20 (Office): one group customer's statement, open invoices of every entity, aged. */
export function GroupStatementScreen({
  s,
  t,
  locale,
}: {
  s: GroupStatementState
  t: Translate
  locale: string
}) {
  if (s.statement.isPending) return <Skeleton className="h-24 w-full" />
  if (s.statement.isError)
    return <Notice variant="error" title={errorText(t, s.statement.error)} />
  const st = s.statement.data!.data
  const run = s.detail.data?.data
  const name = (id: string) =>
    st.sources.find((x) => x.entity_id === id)?.entity_label ??
    st.party.links.find((l) => l.entity_id === id)?.entity_label ??
    id
  const confirmed = st.party.links.some((l) => l.status === "confirmed")
  return (
    <div className="flex flex-col gap-4">
      <h2 className="text-lg font-semibold break-words">{st.party.label}</h2>
      {confirmed ? (
        <Button
          className="min-h-11 self-start"
          disabled={s.starting || run?.status === "running"}
          onClick={() => s.start()}
        >
          {s.starting ? t("checking") : t("read")}
        </Button>
      ) : (
        <Notice variant="info" title={t("needConfirmed")} />
      )}
      {s.startError ? (
        <Notice variant="error" title={errorText(t, s.startError)} />
      ) : null}
      {s.detail.isError && (
        <Notice variant="error" title={errorText(t, s.detail.error)} />
      )}
      <Running run={run} t={t} />
      {st.group_run_id === null ? (
        <Notice variant="info" title={t("noStatement")} />
      ) : (
        <section className="flex flex-col gap-3" aria-label={t("statement")}>
          <p className="text-sm text-muted-foreground">
            {t("asOf", { date: day(locale, st.as_of) })}
          </p>
          <EntityAge sources={st.sources} t={t} locale={locale} />
          {st.per_currency.length === 0 ? (
            <Notice variant="success" title={t("nothingOpen")} />
          ) : (
            <ul className="flex flex-col gap-2" aria-label={t("perCurrency")}>
              {st.per_currency.map((c) => (
                <Currency
                  key={c.currency_ref}
                  c={c}
                  name={name}
                  t={t}
                  locale={locale}
                />
              ))}
            </ul>
          )}
        </section>
      )}
      <p className="text-xs text-muted-foreground">{t("wording")}</p>
    </div>
  )
}
