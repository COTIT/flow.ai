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
  InTransitLineView,
  InTransitRuleInputView,
  InTransitRuleView,
  InTransitRunView,
  InTransitSummaryView,
  Translate,
} from "./in-transit-types"
import { intercompanyErrorText as errorText } from "./intercompany"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
}

/** What the in-transit screen needs from its hook (`useInTransitScreen`). */
export type InTransitState = {
  entities: Query<{ data: EntityView[] }>
  rules: Query<{ data: InTransitRuleView[] }>
  saving: boolean
  saved: boolean
  saveError: unknown
  save(rows: InTransitRuleInputView[]): void
  runs: Query<{ data: InTransitSummaryView[] }>
  selected: string | null
  select(id: string): void
  state: string | null
  filter(state: string | null): void
  detail: Query<{ data: InTransitRunView }>
  starting: boolean
  startError: unknown
  start(v: { entity_id?: string; as_of?: string }): void
}

const STATES = [
  "open",
  "partly_received",
  "received",
  "over_received",
  "unlinked",
  "ambiguous",
] as const
const LINKS = ["ref_template", "erpnext_reference", "sayla_link"] as const

function word(t: Translate, group: string, code: string) {
  const key = `${group}.${code}`
  return t.has && !t.has(key) ? t(`${group}.unknown`) : t(key)
}

function when(locale: string, iso: string) {
  return new Intl.DateTimeFormat(locale, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(iso))
}

/** A plain `YYYY-MM-DD` as a local date, never shifted by time zone. */
function dayText(locale: string, iso: string) {
  return new Intl.DateTimeFormat(locale, {
    dateStyle: "medium",
    timeZone: "UTC",
  }).format(new Date(`${iso}T00:00:00Z`))
}

function today() {
  return new Date().toISOString().slice(0, 10)
}

/** WF-10 (Office): what is on the way between the group's entities, and what is late. */
export function InTransitScreen({
  s,
  t,
  locale,
}: {
  s: InTransitState
  t: Translate
  locale: string
}) {
  const entities = s.entities.data?.data ?? []
  const name = (id: string) =>
    entities.find((e) => e.id === id)?.legal_name ?? t("unknownEntity")
  if (s.entities.isPending || s.rules.isPending)
    return <Skeleton className="h-40 w-full" />
  if (s.entities.isError || s.rules.isError)
    return (
      <Notice
        variant="error"
        title={errorText(t, s.entities.error ?? s.rules.error)}
      />
    )
  if (entities.length < 2)
    return (
      <EmptyState
        title={t("noEntities.title")}
        description={t("noEntities.body")}
      />
    )
  const rules = s.rules.data!.data
  return (
    <div className="flex flex-col gap-4">
      <Rules
        key={JSON.stringify(rules)}
        s={s}
        t={t}
        entities={entities}
        rules={rules}
      />
      {rules.length > 0 && <Check s={s} t={t} entities={entities} />}
      <History s={s} t={t} locale={locale} />
      {s.selected && s.detail.isPending && <Skeleton className="h-40 w-full" />}
      {s.detail.isError && (
        <Notice variant="error" title={errorText(t, s.detail.error)} />
      )}
      {s.detail.data && (
        <RunView
          run={s.detail.data.data}
          s={s}
          t={t}
          locale={locale}
          name={name}
        />
      )}
      <p className="text-xs text-muted-foreground">{t("wording")}</p>
    </div>
  )
}

function Select({
  id,
  label,
  value,
  set,
  children,
}: {
  id: string
  label: string
  value: string
  set(v: string): void
  children: React.ReactNode
}) {
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <Label htmlFor={id}>{label}</Label>
      <select
        id={id}
        value={value}
        onChange={(e) => set(e.target.value)}
        className="min-h-11 w-full min-w-0 rounded-md border bg-background px-3"
      >
        {children}
      </select>
    </div>
  )
}

function Rules({
  s,
  t,
  entities,
  rules,
}: {
  s: InTransitState
  t: Translate
  entities: EntityView[]
  rules: InTransitRuleView[]
}) {
  const [rows, setRows] = React.useState<
    (Omit<InTransitRuleInputView, "window_days" | "template"> & {
      template: string
      window_days: string
    })[]
  >(() =>
    rules.map((r) => ({
      entity_id: r.entity_id,
      counterparty_entity_id: r.counterparty_entity_id,
      link_rule: r.link_rule,
      template: r.template ?? "",
      window_days: String(r.window_days),
    }))
  )
  const parsed = rows.map((r) => {
    const days = Number(r.window_days)
    const tpl = r.template.trim()
    const ok =
      r.entity_id !== r.counterparty_entity_id &&
      Number.isInteger(days) &&
      days >= 1 &&
      days <= 365 &&
      (r.link_rule !== "ref_template" || tpl.includes("{shipment}"))
    return ok
      ? {
          entity_id: r.entity_id,
          counterparty_entity_id: r.counterparty_entity_id,
          link_rule: r.link_rule,
          template: r.link_rule === "ref_template" ? tpl : null,
          window_days: days,
        }
      : null
  })
  const valid = parsed.every((p) => p !== null)
  const set = (i: number, patch: Partial<(typeof rows)[number]>) =>
    setRows(rows.map((r, j) => (j === i ? { ...r, ...patch } : r)))
  return (
    <form
      className="flex flex-col gap-3 rounded-lg border p-3"
      aria-label={t("rules.title")}
      onSubmit={(e) => {
        e.preventDefault()
        if (valid) s.save(parsed as InTransitRuleInputView[])
      }}
    >
      <h2 className="font-semibold">{t("rules.title")}</h2>
      <p className="text-sm text-muted-foreground">{t("rules.intro")}</p>
      {rows.length === 0 && (
        <p className="text-sm text-muted-foreground">{t("rules.none")}</p>
      )}
      <ul className="flex flex-col gap-3">
        {rows.map((r, i) => (
          <li
            key={i}
            className="grid grid-cols-1 gap-2 rounded-md border p-2 sm:grid-cols-2 lg:grid-cols-[1fr_1fr_1fr_1fr_6rem_auto] lg:items-end"
          >
            <Select
              id={`it-from-${i}`}
              label={t("rules.from")}
              value={r.entity_id}
              set={(v) => set(i, { entity_id: v })}
            >
              {entities.map((e) => (
                <option key={e.id} value={e.id}>
                  {e.legal_name}
                </option>
              ))}
            </Select>
            <Select
              id={`it-to-${i}`}
              label={t("rules.to")}
              value={r.counterparty_entity_id}
              set={(v) => set(i, { counterparty_entity_id: v })}
            >
              {entities.map((e) => (
                <option key={e.id} value={e.id}>
                  {e.legal_name}
                </option>
              ))}
            </Select>
            <Select
              id={`it-link-${i}`}
              label={t("rules.link")}
              value={r.link_rule}
              set={(v) => set(i, { link_rule: v })}
            >
              {LINKS.map((l) => (
                <option key={l} value={l}>
                  {t(`linkRule.${l}`)}
                </option>
              ))}
            </Select>
            <div className="flex min-w-0 flex-col gap-1">
              <Label htmlFor={`it-tpl-${i}`}>{t("rules.template")}</Label>
              <Input
                id={`it-tpl-${i}`}
                className="min-h-11"
                maxLength={200}
                disabled={r.link_rule !== "ref_template"}
                placeholder="{shipment}"
                value={r.link_rule === "ref_template" ? r.template : ""}
                aria-invalid={parsed[i] === null}
                onChange={(e) => set(i, { template: e.target.value })}
              />
            </div>
            <div className="flex min-w-0 flex-col gap-1">
              <Label htmlFor={`it-days-${i}`}>{t("rules.window")}</Label>
              <Input
                id={`it-days-${i}`}
                className="min-h-11"
                inputMode="numeric"
                value={r.window_days}
                onChange={(e) => set(i, { window_days: e.target.value })}
              />
            </div>
            <Button
              type="button"
              variant="outline"
              className="min-h-11"
              onClick={() => setRows(rows.filter((_, j) => j !== i))}
            >
              {t("rules.remove")}
            </Button>
          </li>
        ))}
      </ul>
      {!valid && <Notice variant="warning" title={t("rules.invalid")} />}
      {rows.some((r) => r.link_rule === "sayla_link") && (
        <Notice variant="info" title={t("rules.saylaLink")} />
      )}
      {s.saveError ? (
        <Notice variant="error" title={errorText(t, s.saveError)} />
      ) : null}
      {s.saved && <Notice variant="success" title={t("rules.saved")} />}
      <div className="flex flex-wrap gap-2">
        <Button
          type="button"
          variant="outline"
          className="min-h-11"
          onClick={() =>
            setRows([
              ...rows,
              {
                entity_id: entities[0]!.id,
                counterparty_entity_id: entities[1]!.id,
                link_rule: "ref_template",
                template: "{shipment}",
                window_days: "7",
              },
            ])
          }
        >
          {t("rules.add")}
        </Button>
        <Button
          type="submit"
          className="min-h-11"
          disabled={!valid || s.saving}
        >
          {s.saving ? t("rules.saving") : t("rules.save")}
        </Button>
      </div>
    </form>
  )
}

function Check({
  s,
  t,
  entities,
}: {
  s: InTransitState
  t: Translate
  entities: EntityView[]
}) {
  const [entity, setEntity] = React.useState("")
  const [asOf, setAsOf] = React.useState(today)
  const running = s.detail.data?.data.status === "running"
  return (
    <form
      className="flex flex-col gap-2 rounded-lg border p-3"
      aria-label={t("checkTitle")}
      onSubmit={(e) => {
        e.preventDefault()
        s.start({
          ...(entity ? { entity_id: entity } : {}),
          ...(asOf ? { as_of: asOf } : {}),
        })
      }}
    >
      <p className="text-sm text-muted-foreground">{t("hint")}</p>
      <div className="grid grid-cols-1 gap-2 sm:grid-cols-[1fr_1fr_auto] sm:items-end">
        <Select
          id="it-entity"
          label={t("entity")}
          value={entity}
          set={setEntity}
        >
          <option value="">{t("allEntities")}</option>
          {entities.map((e) => (
            <option key={e.id} value={e.id}>
              {e.legal_name}
            </option>
          ))}
        </Select>
        <div className="flex min-w-0 flex-col gap-1">
          <Label htmlFor="it-asof">{t("asOf")}</Label>
          <Input
            id="it-asof"
            type="date"
            className="min-h-11"
            value={asOf}
            onChange={(e) => setAsOf(e.target.value)}
          />
        </div>
        <Button
          type="submit"
          className="min-h-11"
          disabled={s.starting || running}
        >
          {s.starting ? t("checking") : t("check")}
        </Button>
      </div>
      {s.startError ? (
        <Notice variant="error" title={errorText(t, s.startError)} />
      ) : null}
    </form>
  )
}

function History({
  s,
  t,
  locale,
}: {
  s: InTransitState
  t: Translate
  locale: string
}) {
  const runs = s.runs.data?.data ?? []
  if (s.runs.isPending) return <Skeleton className="h-11 w-full" />
  if (s.runs.isError)
    return <Notice variant="error" title={errorText(t, s.runs.error)} />
  if (runs.length === 0)
    return <EmptyState title={t("empty.title")} description={t("empty.body")} />
  return (
    <div className="flex flex-wrap gap-2" aria-label={t("history")}>
      {runs.slice(0, 6).map((r) => (
        <Button
          key={r.group_run_id}
          variant={r.group_run_id === s.selected ? "default" : "outline"}
          size="sm"
          className="min-h-11"
          onClick={() => s.select(r.group_run_id)}
        >
          {when(locale, r.created_at)}
        </Button>
      ))}
    </div>
  )
}

function RunView({
  run,
  s,
  t,
  locale,
  name,
}: {
  run: InTransitRunView
  s: InTransitState
  t: Translate
  locale: string
  name: (id: string) => string
}) {
  const late = run.lines.filter((l) => l.late).length
  const total = STATES.reduce((n, k) => n + run.counts[k], 0)
  return (
    <section className="flex flex-col gap-3" aria-label={t("resultLabel")}>
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="min-w-0 font-semibold break-words">
          {t("resultTitle", { date: dayText(locale, run.as_of) })}
        </h2>
        <Badge variant={run.status === "failed" ? "destructive" : "outline"}>
          {word(t, "status", run.status)}
        </Badge>
      </div>
      <EntityAge sources={run.sources} t={t} locale={locale} />
      {run.status === "running" ? (
        <Notice variant="info" title={t("running")} />
      ) : late > 0 ? (
        <Notice variant="warning" title={t("late", { n: String(late) })}>
          {t("noWrite")}
        </Notice>
      ) : total > 0 ? (
        <Notice variant="success" title={t("onTime")} />
      ) : run.status !== "failed" ? (
        <Notice variant="info" title={t("nothing")} />
      ) : null}
      {run.counts.unlinked > 0 && (
        <Notice
          variant="info"
          title={t("unlinkedHint", { n: String(run.counts.unlinked) })}
        />
      )}
      {total > 0 && (
        <div className="flex flex-wrap gap-2" aria-label={t("filter")}>
          <Button
            size="sm"
            className="min-h-11"
            variant={s.state === null ? "default" : "outline"}
            aria-pressed={s.state === null}
            onClick={() => s.filter(null)}
          >
            {t("all", { n: String(total) })}
          </Button>
          {STATES.filter((k) => run.counts[k] > 0).map((k) => (
            <Button
              key={k}
              size="sm"
              className="min-h-11"
              variant={s.state === k ? "default" : "outline"}
              aria-pressed={s.state === k}
              onClick={() => s.filter(k)}
            >
              {word(t, "state", k)} · {run.counts[k]}
            </Button>
          ))}
        </div>
      )}
      {run.lines.length > 0 && (
        <ul className="flex flex-col gap-2" aria-label={t("lines")}>
          {run.lines.map((l, i) => (
            <Line
              key={`${l.shipment_label}-${l.item_label}-${i}`}
              l={l}
              t={t}
              locale={locale}
              name={name}
            />
          ))}
        </ul>
      )}
    </section>
  )
}

function Line({
  l,
  t,
  locale,
  name,
}: {
  l: InTransitLineView
  t: Translate
  locale: string
  name: (id: string) => string
}) {
  return (
    <li className="flex flex-col gap-1 rounded-lg border p-3 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <span className="min-w-0 flex-1 font-medium break-words">
          {l.shipment_label} · {l.item_label}
        </span>
        <Badge
          variant={l.state === "over_received" ? "destructive" : "outline"}
        >
          {word(t, "state", l.state)}
        </Badge>
        {l.late && <Badge variant="destructive">{t("lateBadge")}</Badge>}
        {l.case_id && <Badge variant="outline">{t("caseOpen")}</Badge>}
      </div>
      <span className="break-words text-muted-foreground">
        {t("route", {
          from: name(l.entity_id),
          to: name(l.counterparty_entity_id),
          date: dayText(locale, l.shipped_on),
        })}
      </span>
      <span className="tabular-nums">
        {t("qty", {
          shipped: l.shipped_qty,
          received: l.received_qty,
          open: l.open_qty,
        })}
        {" · "}
        {t("days", { n: String(l.days_in_transit) })}
      </span>
      {l.item_party_id === null && (
        <span className="text-xs text-muted-foreground">{t("unmapped")}</span>
      )}
    </li>
  )
}
