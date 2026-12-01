"use client"

import * as React from "react"

import { Badge } from "../badge"
import { Button } from "../button"
import { EmptyState } from "../empty-state"
import { Input } from "../input"
import { Label } from "../label"
import { Notice } from "../notice"
import { Skeleton } from "../skeleton"
import type {
  ClosePackEntityView,
  ClosePackView,
  GroupAccountView,
  GroupEntityView,
  Translate,
} from "./close-pack-types"
import { EntityAge } from "./entity-age"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
}

type ChartRow = { code: string; name: string; class: string }
type MapRow = { account_ext_id: string; group_account_id: string }

/** What the group close screen needs from its hook (`useGroupCloseScreen`). */
export type GroupCloseState = {
  entities: Query<{ data: GroupEntityView[] }>
  accounts: Query<{ data: GroupAccountView[] }>
  /** The pack on screen, if one is chosen. */
  pack: Query<{ data: ClosePackView }> | null
  preparing: boolean
  prepareError: unknown
  prepare(periodEnd: string): void
  savingChart: boolean
  chartError: unknown
  chartSaved: boolean
  saveChart(rows: ChartRow[]): void
  savingMap: string | null
  mapError: unknown
  mapSaved: string | null
  saveMap(entity: string, rows: MapRow[]): void
  download(): void
}

const CLASSES = ["asset", "liability", "equity", "income", "expense"]

/** API failure as a sentence; raw codes never reach the screen. */
export function groupCloseErrorText(t: Translate, error: unknown) {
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

/** A plain `YYYY-MM-DD` as a local date, never shifted by time zone. */
function dayText(locale: string, iso: string) {
  return new Intl.DateTimeFormat(locale, {
    dateStyle: "medium",
    timeZone: "UTC",
  }).format(new Date(`${iso}T00:00:00Z`))
}

/** WF-12 (Office): is the group's month-end pack ready? */
export function GroupCloseScreen({
  s,
  t,
  locale,
}: {
  s: GroupCloseState
  t: Translate
  locale: string
}) {
  const [end, setEnd] = React.useState(lastDayOfPreviousMonth)
  if (s.entities.isPending) return <Skeleton className="h-24 w-full" />
  if (s.entities.isError)
    return (
      <Notice
        variant="error"
        title={groupCloseErrorText(t, s.entities.error)}
      />
    )
  const active = (s.entities.data?.data ?? []).filter(
    (e) => e.status === "active"
  )
  if (active.length === 0)
    return (
      <EmptyState
        title={t("empty.title")}
        description={t("empty.body")}
        action={
          <a
            className="inline-flex min-h-11 items-center underline"
            href="/settings/integrations/entities"
          >
            {t("empty.action")}
          </a>
        }
      />
    )
  const name = (id: string) =>
    s.entities.data?.data.find((e) => e.id === id)?.legal_name ?? id
  const pack = s.pack?.data?.data
  return (
    <div className="flex flex-col gap-4">
      <form
        className="grid gap-3 rounded-lg border p-3 sm:grid-cols-[1fr_auto] sm:items-end"
        onSubmit={(e) => {
          e.preventDefault()
          s.prepare(end)
        }}
      >
        <div className="flex min-w-0 flex-col gap-1">
          <Label htmlFor="gc-end">{t("form.periodEnd")}</Label>
          <Input
            id="gc-end"
            type="date"
            className="min-h-11"
            value={end}
            onChange={(e) => setEnd(e.target.value)}
          />
        </div>
        <Button
          type="submit"
          className="min-h-11"
          disabled={s.preparing || !end}
        >
          {s.preparing ? t("form.preparing") : t("form.prepare")}
        </Button>
      </form>
      {s.prepareError ? (
        <Notice
          variant="error"
          title={groupCloseErrorText(t, s.prepareError)}
        />
      ) : null}
      {s.pack?.isPending && <Skeleton className="h-40 w-full" />}
      {s.pack?.isError && (
        <Notice variant="error" title={groupCloseErrorText(t, s.pack.error)} />
      )}
      {pack && <PackView pack={pack} s={s} t={t} locale={locale} name={name} />}
      <ChartEditor s={s} t={t} />
    </div>
  )
}

function PackView({
  pack,
  s,
  t,
  locale,
  name,
}: {
  pack: ClosePackView
  s: GroupCloseState
  t: Translate
  locale: string
  name: (id: string) => string
}) {
  const running = pack.run_status === "running"
  const open = pack.entities.filter((e) => e.status !== "fetched").length
  return (
    <section className="flex flex-col gap-3" aria-label={t("resultLabel")}>
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="min-w-0 font-semibold break-words">
          {t("packTitle", { date: dayText(locale, pack.period_end) })}
        </h2>
        <Badge variant={pack.status === "ready" ? "default" : "outline"}>
          {word(t, "status", pack.status)}
        </Badge>
      </div>
      <p className="text-sm text-muted-foreground">{t("label")}</p>
      <EntityAge sources={pack.sources} t={t} locale={locale} />
      {running ? (
        <Notice variant="info" title={t("running")} />
      ) : pack.status === "ready" ? (
        <Notice variant="success" title={t("ready")} />
      ) : pack.status === "stale" ? (
        <Notice variant="warning" title={t("stale")} />
      ) : (
        <Notice variant="warning" title={t("notReady", { n: String(open) })} />
      )}
      {pack.open_ic_cases > 0 && (
        <p className="text-sm">
          {t("openCases", { n: String(pack.open_ic_cases) })}{" "}
          <a
            className="inline-flex min-h-11 items-center underline"
            href="/integrations/intercompany"
          >
            {t("openCasesLink")}
          </a>
        </p>
      )}
      <ul className="flex flex-col gap-2" aria-label={t("entitiesLabel")}>
        {pack.entities.map((e) => (
          <EntityRow key={e.entity_id} e={e} s={s} t={t} />
        ))}
      </ul>
      {pack.totals.length > 0 && (
        <div className="flex flex-col gap-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="font-medium">{t("totals.title")}</h3>
            <Button
              variant="outline"
              className="min-h-11"
              onClick={() => s.download()}
            >
              {t("totals.csv")}
            </Button>
          </div>
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead>
                <tr className="text-left">
                  <th className="p-2">{t("totals.account")}</th>
                  <th className="p-2">{t("totals.currency")}</th>
                  <th className="p-2 text-right">{t("totals.debit")}</th>
                  <th className="p-2 text-right">{t("totals.credit")}</th>
                </tr>
              </thead>
              <tbody>
                {pack.totals.map((r) => (
                  <tr
                    key={`${r.group_account_id ?? "none"}-${r.currency_ref}`}
                    className="border-t"
                  >
                    <td className="p-2 break-words">
                      {r.code ? `${r.code} ${r.name ?? ""}` : t("unmapped")}
                    </td>
                    <td className="p-2">{r.currency_ref}</td>
                    <td className="p-2 text-right tabular-nums">{r.debit}</td>
                    <td className="p-2 text-right tabular-nums">{r.credit}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <p className="text-xs text-muted-foreground">{t("totals.hint")}</p>
        </div>
      )}
      <div className="flex flex-col gap-2">
        <h3 className="font-medium">{t("eliminations.title")}</h3>
        {pack.eliminations.length === 0 ? (
          <p className="text-sm text-muted-foreground">
            {t("eliminations.none")}
          </p>
        ) : (
          <ul className="flex flex-col gap-1 text-sm">
            {pack.eliminations.map((x) => (
              <li
                key={`${x.ic_recon_run_id}-${x.currency_ref}`}
                className="flex flex-wrap gap-2 rounded-lg border p-3"
              >
                <span className="min-w-0 flex-1 break-words">
                  {name(x.entity_id)} ↔ {name(x.counterparty_entity_id)}
                </span>
                <span className="tabular-nums">
                  {x.amount} {x.currency_ref}
                </span>
              </li>
            ))}
          </ul>
        )}
        <p className="text-xs text-muted-foreground">
          {t("eliminations.hint")}
        </p>
      </div>
      <p className="text-xs text-muted-foreground">{t("wording")}</p>
    </section>
  )
}

function EntityRow({
  e,
  s,
  t,
}: {
  e: ClosePackEntityView
  s: GroupCloseState
  t: Translate
}) {
  const accounts = (s.accounts.data?.data ?? []).filter((a) => a.active)
  const [picks, setPicks] = React.useState<Record<string, string>>({})
  const chosen = e.unmapped_accounts
    .filter((x) => picks[x])
    .map((x) => ({ account_ext_id: x, group_account_id: picks[x]! }))
  return (
    <li className="flex flex-col gap-2 rounded-lg border p-3 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <span className="min-w-0 flex-1 font-medium break-words">
          {e.entity_label}
        </span>
        <Badge
          variant={
            e.status === "fetched"
              ? "secondary"
              : e.status === "unbalanced" || e.status === "missing"
                ? "destructive"
                : "outline"
          }
        >
          {word(t, "entity", e.status)}
        </Badge>
      </div>
      {e.unmapped_accounts.length > 0 && (
        <div className="flex flex-col gap-2">
          <p className="text-muted-foreground">{t("map.intro")}</p>
          {accounts.length === 0 ? (
            <p className="text-muted-foreground">{t("map.noChart")}</p>
          ) : (
            e.unmapped_accounts.map((x) => (
              <div
                key={x}
                className="grid gap-1 sm:grid-cols-[minmax(0,12rem)_1fr] sm:items-center"
              >
                <Label
                  htmlFor={`map-${e.entity_id}-${x}`}
                  className="break-all"
                >
                  {x}
                </Label>
                <select
                  id={`map-${e.entity_id}-${x}`}
                  value={picks[x] ?? ""}
                  onChange={(ev) =>
                    setPicks((p) => ({ ...p, [x]: ev.target.value }))
                  }
                  className="min-h-11 min-w-0 rounded-md border bg-background px-3"
                >
                  <option value="">{t("map.choose")}</option>
                  {accounts.map((a) => (
                    <option key={a.id} value={a.id}>
                      {a.code} {a.name}
                    </option>
                  ))}
                </select>
              </div>
            ))
          )}
          {accounts.length > 0 && (
            <Button
              variant="outline"
              className="min-h-11 self-start"
              disabled={chosen.length === 0 || s.savingMap === e.entity_id}
              onClick={() => s.saveMap(e.entity_id, chosen)}
            >
              {t("map.save")}
            </Button>
          )}
          {s.mapSaved === e.entity_id && (
            <Notice variant="success" title={t("map.saved")} />
          )}
          {s.mapError && s.savingMap === null && s.mapSaved !== e.entity_id ? (
            <Notice
              variant="error"
              title={groupCloseErrorText(t, s.mapError)}
            />
          ) : null}
        </div>
      )}
    </li>
  )
}

function ChartEditor({ s, t }: { s: GroupCloseState; t: Translate }) {
  const saved = s.accounts.data?.data
  const [rows, setRows] = React.useState<ChartRow[] | null>(null)
  const list =
    rows ??
    (saved ?? []).map((a) => ({ code: a.code, name: a.name, class: a.class }))
  const set = (i: number, patch: Partial<ChartRow>) =>
    setRows(list.map((r, j) => (j === i ? { ...r, ...patch } : r)))
  return (
    <details className="rounded-lg border p-3">
      <summary className="min-h-11 cursor-pointer content-center font-medium">
        {t("chart.title", { n: String(saved?.length ?? 0) })}
      </summary>
      <div className="mt-3 flex flex-col gap-3">
        <p className="text-sm text-muted-foreground">{t("chart.intro")}</p>
        {list.map((r, i) => (
          <div
            key={i}
            className="grid gap-2 rounded-md border p-2 sm:grid-cols-[8rem_1fr_10rem_auto] sm:items-end"
          >
            <div className="flex min-w-0 flex-col gap-1">
              <Label htmlFor={`gc-code-${i}`}>{t("chart.code")}</Label>
              <Input
                id={`gc-code-${i}`}
                className="min-h-11"
                value={r.code}
                onChange={(e) => set(i, { code: e.target.value })}
              />
            </div>
            <div className="flex min-w-0 flex-col gap-1">
              <Label htmlFor={`gc-name-${i}`}>{t("chart.name")}</Label>
              <Input
                id={`gc-name-${i}`}
                className="min-h-11"
                value={r.name}
                onChange={(e) => set(i, { name: e.target.value })}
              />
            </div>
            <div className="flex min-w-0 flex-col gap-1">
              <Label htmlFor={`gc-class-${i}`}>{t("chart.class")}</Label>
              <select
                id={`gc-class-${i}`}
                value={r.class}
                onChange={(e) => set(i, { class: e.target.value })}
                className="min-h-11 rounded-md border bg-background px-3"
              >
                {CLASSES.map((c) => (
                  <option key={c} value={c}>
                    {word(t, "class", c)}
                  </option>
                ))}
              </select>
            </div>
            <Button
              type="button"
              variant="ghost"
              className="min-h-11"
              onClick={() => setRows(list.filter((_, j) => j !== i))}
            >
              {t("chart.remove")}
            </Button>
          </div>
        ))}
        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            variant="outline"
            className="min-h-11"
            onClick={() =>
              setRows([...list, { code: "", name: "", class: "asset" }])
            }
          >
            {t("chart.add")}
          </Button>
          <Button
            type="button"
            className="min-h-11"
            disabled={s.savingChart}
            onClick={() => s.saveChart(list)}
          >
            {t("chart.save")}
          </Button>
        </div>
        {s.chartSaved && <Notice variant="success" title={t("chart.saved")} />}
        {s.chartError ? (
          <Notice
            variant="error"
            title={groupCloseErrorText(t, s.chartError)}
          />
        ) : null}
      </div>
    </details>
  )
}
