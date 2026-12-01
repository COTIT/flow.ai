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
  CustomerViewLineView,
  CustomerViewRunView,
  CustomerViewSummaryView,
  PartyLinkView,
  PartyView,
  Translate,
} from "./customer-view-types"
import { intercompanyErrorText as errorText } from "./intercompany"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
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

const today = () => new Date().toISOString().slice(0, 10)
const monthStart = () => `${today().slice(0, 8)}01`

/** What the group customers list needs from its hook (`useGroupCustomersScreen`). */
export type GroupCustomersState = {
  parties: Query<{ data: PartyView[] }>
  scanning: boolean
  scanned: boolean
  scanError: unknown
  scan(): void
}

/** WF-11 (Office): group customers, each with its ERP records per entity. */
export function GroupCustomersScreen({
  s,
  t,
  q,
  setQ,
  href,
}: {
  s: GroupCustomersState
  t: Translate
  q: string
  setQ(q: string): void
  href(id: string): string
}) {
  const rows = s.parties.data?.data ?? []
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-col gap-2 sm:flex-row sm:items-end">
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <Label htmlFor="gc-q">{t("list.search")}</Label>
          <Input
            id="gc-q"
            className="min-h-11"
            value={q}
            onChange={(e) => setQ(e.target.value)}
          />
        </div>
        <Button
          variant="outline"
          className="min-h-11"
          disabled={s.scanning}
          onClick={() => s.scan()}
        >
          {s.scanning ? t("list.scanning") : t("list.scan")}
        </Button>
      </div>
      {s.scanned && <Notice variant="info" title={t("list.scanQueued")} />}
      {s.scanError ? (
        <Notice variant="error" title={errorText(t, s.scanError)} />
      ) : null}
      {s.parties.isPending ? (
        <Skeleton className="h-24 w-full" />
      ) : s.parties.isError ? (
        <Notice variant="error" title={errorText(t, s.parties.error)} />
      ) : rows.length === 0 ? (
        <EmptyState
          title={t("list.empty.title")}
          description={t("list.empty.body")}
        />
      ) : (
        <ul className="flex flex-col gap-2">
          {rows.map((p) => {
            const confirmed = p.links.filter((l) => l.status === "confirmed")
            const suggested = p.links.filter((l) => l.status === "suggested")
            return (
              <li key={p.id}>
                <a
                  href={href(p.id)}
                  className="flex min-h-11 flex-wrap items-center gap-2 rounded-lg border p-3 hover:bg-muted"
                >
                  <span className="min-w-0 flex-1 font-medium break-words">
                    {p.label}
                  </span>
                  <span className="text-sm text-muted-foreground">
                    {t("list.entities", {
                      n: String(
                        new Set(confirmed.map((l) => l.entity_id)).size
                      ),
                    })}
                  </span>
                  {suggested.length > 0 && (
                    <Badge variant="outline">
                      {t("list.toConfirm", { n: String(suggested.length) })}
                    </Badge>
                  )}
                </a>
              </li>
            )
          })}
        </ul>
      )}
      <p className="text-xs text-muted-foreground">{t("wording")}</p>
    </div>
  )
}

/** What one group customer's screen needs from its hook (`useCustomerViewScreen`). */
export type CustomerViewState = {
  party: Query<{ data: PartyView }>
  runs: Query<{ data: CustomerViewSummaryView[] }>
  selected: string | null
  select(id: string): void
  detail: Query<{ data: CustomerViewRunView }>
  starting: boolean
  startError: unknown
  start(from: string, to: string): void
  deciding: boolean
  decideError: unknown
  decide(
    link: string,
    extId: string,
    decision: "confirm" | "reject",
    reason?: string
  ): void
}

/** WF-11 (Office): what we shipped and billed to one group customer across every ERP. */
export function CustomerViewScreen({
  s,
  t,
  locale,
}: {
  s: CustomerViewState
  t: Translate
  locale: string
}) {
  const [from, setFrom] = React.useState(monthStart)
  const [to, setTo] = React.useState(today)
  if (s.party.isPending) return <Skeleton className="h-24 w-full" />
  if (s.party.isError)
    return <Notice variant="error" title={errorText(t, s.party.error)} />
  const party = s.party.data!.data
  const confirmed = party.links.some((l) => l.status === "confirmed")
  const run = s.detail.data?.data
  return (
    <div className="flex flex-col gap-4">
      <h2 className="text-lg font-semibold break-words">{party.label}</h2>
      <Links party={party} s={s} t={t} />
      {confirmed ? (
        <form
          className="grid gap-3 rounded-lg border p-3 sm:grid-cols-3 sm:items-end"
          onSubmit={(e) => {
            e.preventDefault()
            s.start(from, to)
          }}
        >
          <div className="flex min-w-0 flex-col gap-1">
            <Label htmlFor="cv-from">{t("form.from")}</Label>
            <Input
              id="cv-from"
              type="date"
              className="min-h-11"
              value={from}
              onChange={(e) => setFrom(e.target.value)}
            />
          </div>
          <div className="flex min-w-0 flex-col gap-1">
            <Label htmlFor="cv-to">{t("form.to")}</Label>
            <Input
              id="cv-to"
              type="date"
              className="min-h-11"
              value={to}
              onChange={(e) => setTo(e.target.value)}
            />
          </div>
          <Button
            type="submit"
            className="min-h-11"
            disabled={s.starting || !from || !to}
          >
            {s.starting ? t("form.showing") : t("form.show")}
          </Button>
        </form>
      ) : (
        <Notice variant="info" title={t("needConfirmed")} />
      )}
      {s.startError ? (
        <Notice variant="error" title={errorText(t, s.startError)} />
      ) : null}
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
              {dayText(locale, r.date_from)} – {dayText(locale, r.date_to)}
            </Button>
          ))}
        </div>
      )}
      {s.selected && s.detail.isPending && <Skeleton className="h-40 w-full" />}
      {s.detail.isError && (
        <Notice variant="error" title={errorText(t, s.detail.error)} />
      )}
      {run && <RunView run={run} t={t} locale={locale} />}
      <p className="text-xs text-muted-foreground">{t("wording")}</p>
    </div>
  )
}

function Links({
  party,
  s,
  t,
}: {
  party: PartyView
  s: CustomerViewState
  t: Translate
}) {
  const [rejecting, setRejecting] = React.useState<string | null>(null)
  const [reason, setReason] = React.useState("")
  const live = party.links.filter((l) => l.status !== "rejected")
  return (
    <section className="flex flex-col gap-2" aria-label={t("links.title")}>
      <h3 className="font-medium">{t("links.title")}</h3>
      {s.decideError ? (
        <Notice variant="error" title={errorText(t, s.decideError)} />
      ) : null}
      {live.length === 0 && (
        <p className="text-sm text-muted-foreground">{t("links.none")}</p>
      )}
      <ul className="flex flex-col gap-2">
        {live.map((l: PartyLinkView) => (
          <li
            key={l.id}
            className="flex flex-col gap-2 rounded-lg border p-3 text-sm sm:flex-row sm:items-center"
          >
            <span className="min-w-0 flex-1 break-words">
              <span className="font-medium">{l.entity_label}</span> · {l.ext_id}
            </span>
            <span className="text-muted-foreground">
              {word(t, "basis", l.match_basis)}
            </span>
            <Badge variant={l.status === "confirmed" ? "secondary" : "outline"}>
              {word(t, "linkStatus", l.status)}
            </Badge>
            {l.status === "suggested" && rejecting !== l.id && (
              <div className="flex gap-2">
                <Button
                  size="sm"
                  className="min-h-11"
                  disabled={s.deciding}
                  onClick={() => s.decide(l.id, l.ext_id, "confirm")}
                >
                  {t("links.confirm")}
                </Button>
                <Button
                  size="sm"
                  variant="outline"
                  className="min-h-11"
                  disabled={s.deciding}
                  onClick={() => setRejecting(l.id)}
                >
                  {t("links.reject")}
                </Button>
              </div>
            )}
            {rejecting === l.id && (
              <form
                className="flex flex-col gap-2 sm:flex-row"
                onSubmit={(e) => {
                  e.preventDefault()
                  s.decide(l.id, l.ext_id, "reject", reason.trim())
                  setRejecting(null)
                  setReason("")
                }}
              >
                <Label htmlFor={`why-${l.id}`} className="sr-only">
                  {t("links.reason")}
                </Label>
                <Input
                  id={`why-${l.id}`}
                  className="min-h-11"
                  placeholder={t("links.reason")}
                  value={reason}
                  onChange={(e) => setReason(e.target.value)}
                />
                <Button
                  type="submit"
                  size="sm"
                  variant="outline"
                  className="min-h-11"
                  disabled={!reason.trim()}
                >
                  {t("links.rejectConfirm")}
                </Button>
              </form>
            )}
          </li>
        ))}
      </ul>
    </section>
  )
}

function RunView({
  run,
  t,
  locale,
}: {
  run: CustomerViewRunView
  t: Translate
  locale: string
}) {
  const name = (id: string) =>
    run.sources.find((x) => x.entity_id === id)?.entity_label ?? id
  return (
    <section className="flex flex-col gap-3" aria-label={t("resultLabel")}>
      <div className="flex flex-wrap items-center gap-2">
        <h3 className="min-w-0 font-semibold break-words">
          {dayText(locale, run.date_from)} – {dayText(locale, run.date_to)}
        </h3>
        <Badge variant={run.status === "failed" ? "destructive" : "outline"}>
          {word(t, "status", run.status)}
        </Badge>
      </div>
      <EntityAge sources={run.sources} t={t} locale={locale} />
      {run.status === "running" ? (
        <Notice variant="info" title={t("running")} />
      ) : run.timeline.length === 0 ? (
        <Notice variant="info" title={t("nothing")} />
      ) : null}
      {run.totals.length > 0 && (
        <div className="overflow-x-auto">
          <table className="w-full text-sm">
            <thead>
              <tr className="text-left">
                <th className="p-2">{t("totals.entity")}</th>
                <th className="p-2">{t("totals.kind")}</th>
                <th className="p-2 text-right">{t("totals.count")}</th>
                <th className="p-2 text-right">{t("totals.amount")}</th>
              </tr>
            </thead>
            <tbody>
              {run.totals.map((x) => (
                <tr
                  key={`${x.entity_id}-${x.kind}-${x.currency_ref}`}
                  className="border-t"
                >
                  <td className="p-2 break-words">{name(x.entity_id)}</td>
                  <td className="p-2">{word(t, "kind", x.kind)}</td>
                  <td className="p-2 text-right tabular-nums">{x.count}</td>
                  <td className="p-2 text-right tabular-nums">
                    {x.amount === null
                      ? "—"
                      : `${x.amount} ${x.currency_ref ?? ""}`}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <ul className="flex flex-col gap-2" aria-label={t("timeline")}>
        {run.timeline.map((l) => (
          <LineRow
            key={l.record_id}
            l={l}
            t={t}
            locale={locale}
            name={name(l.entity_id)}
          />
        ))}
      </ul>
    </section>
  )
}

function LineRow({
  l,
  t,
  locale,
  name,
}: {
  l: CustomerViewLineView
  t: Translate
  locale: string
  name: string
}) {
  return (
    <li className="flex flex-col gap-1 rounded-lg border p-3 text-sm sm:flex-row sm:items-center sm:gap-3">
      <span className="min-w-0 flex-1 break-words">
        <span className="font-medium">{name}</span> · {word(t, "kind", l.kind)}{" "}
        · {l.label}
        {l.doc_date ? ` · ${dayText(locale, l.doc_date)}` : ""}
      </span>
      {l.amount !== null && (
        <span className="tabular-nums">
          {l.amount} {l.currency_ref ?? ""}
        </span>
      )}
    </li>
  )
}
