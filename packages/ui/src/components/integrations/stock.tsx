"use client"

import * as React from "react"
import { Plus, Trash2 } from "lucide-react"

import { Badge } from "../badge"
import { Button } from "../button"
import { Checkbox } from "../checkbox"
import { EmptyState } from "../empty-state"
import { Input } from "../input"
import { Label } from "../label"
import { Notice } from "../notice"
import { Skeleton } from "../skeleton"
import { ReviewCaseCard } from "./matching"
import type { ReviewCaseView, Translate } from "./matching-types"
import type {
  StockCheckView,
  StockLineView,
  StockResult,
  StockScopeInputView,
  StockScopeView,
} from "./stock-types"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
}

/** Line results, the ones a person acts on first. */
export const STOCK_RESULTS: StockResult[] = [
  "discrepancy",
  "stale",
  "unit_unmapped",
  "not_expected_equal",
  "qty_unknown",
  "within_threshold",
  "equal",
]

/** A code as text from `stock.<group>.<code>`; unknown codes read as `unknown`. */
function word(t: Translate, group: string, code: string) {
  const key = `${group}.${code}`
  return t.has && !t.has(key) ? t(`${group}.unknown`) : t(key)
}

/** API failure as a sentence; raw codes never reach the screen. */
export function stockErrorText(t: Translate, error: unknown) {
  const r = (
    error as {
      response?: {
        status?: number
        data?: { message?: string; code?: string }
      }
    } | null
  )?.response
  const code = r?.data?.code
  if (code === "scope_in_use") return t("error.scopeInUse")
  if (code === "snapshot_stale") return t("error.stale")
  if (code === "review_case_already_decided") return t("error.decided")
  if (r?.status === 422) return t("error.invalid")
  if (r?.status === 404) return t("error.notFound")
  if (r?.status === 403) return t("error.forbidden")
  return t("error.unknown")
}

function tone(
  result: string
): "default" | "secondary" | "destructive" | "outline" {
  if (result === "discrepancy") return "destructive"
  if (result === "equal" || result === "within_threshold") return "secondary"
  return "outline"
}

type Row = {
  key: number
  odoo: string
  ns: string
  expected: boolean
  label: string
}

const toRow = (s: StockScopeView, key: number): Row => ({
  key,
  odoo: s.odoo_location_ids.join(", "),
  ns: s.netsuite_location_id,
  expected: s.expected_equal,
  label: s.label,
})

/** Location pairs: which source locations together are compared with which target location. */
export function StockScopeForm({
  t,
  scopes,
  canManage,
  busy,
  onSave,
}: {
  t: Translate
  scopes: StockScopeView[]
  canManage: boolean
  busy: boolean
  onSave(list: StockScopeInputView[]): void
}) {
  const [rows, setRows] = React.useState<Row[]>(() => scopes.map(toRow))
  // saved scopes reset the rows through the parent's `key`
  const next = React.useRef(scopes.length)
  const set = (key: number, patch: Partial<Row>) =>
    setRows((rs) => rs.map((r) => (r.key === key ? { ...r, ...patch } : r)))
  return (
    <form
      className="flex flex-col gap-3"
      data-testid="stock-scopes"
      onSubmit={(e) => {
        e.preventDefault()
        onSave(
          rows.map((r) => ({
            odoo_location_ids: r.odoo
              .split(",")
              .map((x) => x.trim())
              .filter(Boolean),
            netsuite_location_id: r.ns.trim(),
            expected_equal: r.expected,
            label: r.label.trim(),
          }))
        )
      }}
    >
      {rows.length === 0 ? (
        <EmptyState
          title={t("scopesEmpty")}
          description={t("scopesEmptyHint")}
        />
      ) : (
        <ul className="flex flex-col gap-3">
          {rows.map((r, i) => (
            <li
              key={r.key}
              className="grid gap-2 rounded-lg border p-3 sm:grid-cols-2"
              data-testid="stock-scope-row"
            >
              <div className="flex min-w-0 flex-col gap-1">
                <Label htmlFor={`scope-label-${r.key}`}>
                  {t("scopeLabel")}
                </Label>
                <Input
                  id={`scope-label-${r.key}`}
                  value={r.label}
                  maxLength={100}
                  className="max-md:min-h-11"
                  disabled={!canManage}
                  onChange={(e) => set(r.key, { label: e.target.value })}
                />
              </div>
              <div className="flex min-w-0 flex-col gap-1">
                <Label htmlFor={`scope-odoo-${r.key}`}>{t("scopeOdoo")}</Label>
                <Input
                  id={`scope-odoo-${r.key}`}
                  value={r.odoo}
                  inputMode="numeric"
                  className="max-md:min-h-11"
                  disabled={!canManage}
                  onChange={(e) => set(r.key, { odoo: e.target.value })}
                />
              </div>
              <div className="flex min-w-0 flex-col gap-1">
                <Label htmlFor={`scope-ns-${r.key}`}>
                  {t("scopeNetsuite")}
                </Label>
                <Input
                  id={`scope-ns-${r.key}`}
                  value={r.ns}
                  maxLength={100}
                  className="max-md:min-h-11"
                  disabled={!canManage}
                  onChange={(e) => set(r.key, { ns: e.target.value })}
                />
              </div>
              <div className="flex flex-wrap items-end justify-between gap-2">
                <div className="flex min-h-11 items-center gap-2 text-sm">
                  <Checkbox
                    id={`scope-expected-${r.key}`}
                    checked={r.expected}
                    disabled={!canManage}
                    onCheckedChange={(v) =>
                      set(r.key, { expected: v === true })
                    }
                  />
                  <Label htmlFor={`scope-expected-${r.key}`}>
                    {t("scopeExpected")}
                  </Label>
                </div>
                {canManage ? (
                  <Button
                    type="button"
                    variant="ghost"
                    size="lg"
                    className="min-h-11"
                    aria-label={`${t("scopeRemove")} ${i + 1}`}
                    onClick={() =>
                      setRows((rs) => rs.filter((x) => x.key !== r.key))
                    }
                  >
                    <Trash2 aria-hidden />
                  </Button>
                ) : null}
              </div>
            </li>
          ))}
        </ul>
      )}
      {canManage ? (
        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            variant="outline"
            size="lg"
            className="min-h-11"
            onClick={() =>
              setRows((rs) => [
                ...rs,
                {
                  key: next.current++,
                  odoo: "",
                  ns: "",
                  expected: false,
                  label: "",
                },
              ])
            }
          >
            <Plus aria-hidden /> {t("scopeAdd")}
          </Button>
          <Button type="submit" size="lg" className="min-h-11" disabled={busy}>
            {t("scopesSave")}
          </Button>
        </div>
      ) : null}
    </form>
  )
}

/** One item × location line: source and target on hand side by side, the result and why. */
function StockLine({
  t,
  line,
  children,
}: {
  t: Translate
  line: StockLineView
  children?: React.ReactNode
}) {
  return (
    <li
      className="flex flex-col gap-3 rounded-lg border p-3"
      data-testid="stock-line"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="min-w-0 font-medium break-words">
          {line.item_label} · {line.scope_label}
        </span>
        <Badge variant={tone(line.result)}>
          {word(t, "result", line.result)}
        </Badge>
      </div>
      <dl className="grid grid-cols-3 gap-2 text-sm">
        {(
          [
            ["odoo", line.odoo_qty],
            ["netsuite", line.netsuite_qty],
            ["diff", line.diff],
          ] as const
        ).map(([k, v]) => (
          <div key={k} className="flex min-w-0 flex-col">
            <dt className="text-muted-foreground">{t(`column.${k}`)}</dt>
            <dd className="break-words tabular-nums">{v ?? "–"}</dd>
          </div>
        ))}
      </dl>
      {line.reasons.length ? (
        <ul className="flex flex-wrap gap-2">
          {line.reasons.map((r) => (
            <li key={r}>
              <Badge variant="outline">{word(t, "lineReason", r)}</Badge>
            </li>
          ))}
        </ul>
      ) : null}
      {t.has?.(`hint.${line.result}`) ? (
        <p className="text-sm text-muted-foreground">
          {t(`hint.${line.result}`)}
        </p>
      ) : null}
      {children}
    </li>
  )
}

/** The latest check's lines, cases under the lines they belong to. */
export function StockCheckTable({
  t,
  locale,
  lines,
  cases,
  busy,
  onDecide,
}: {
  t: Translate
  locale: string
  lines: StockLineView[]
  cases: ReviewCaseView[]
  busy: boolean
  onDecide(
    c: ReviewCaseView,
    decision: "accept" | "request_correction",
    reason: string
  ): void
}) {
  return (
    <ul className="flex flex-col gap-3" data-testid="stock-check-table">
      {lines.map((l, i) => (
        <StockLine key={`${l.item_label}-${l.scope_label}-${i}`} t={t} line={l}>
          {cases
            .filter((c) => c.id === l.case_id)
            .map((c) => (
              <ReviewCaseCard
                key={c.id}
                t={t}
                locale={locale}
                c={c}
                busy={busy}
                onDecide={(decision, reason) => onDecide(c, decision, reason)}
              />
            ))}
        </StockLine>
      ))}
    </ul>
  )
}

/**
 * Cross-system stock (WF-04) for Office: location pairs, run a check, the latest check with a
 * result filter and its cases. Read-only in both systems; the API decides every result.
 */
export function StockScreen({
  s,
  t: raw,
  locale,
  canManage,
  providers = { source: "odoo", target: "netsuite" },
}: {
  s: {
    result: StockResult | null
    setResult(r: StockResult | null): void
    scopes: Query<{ data: StockScopeView[] }>
    checks: Query<{ data: StockCheckView[] }>
    latest: Query<{ data: StockCheckView }>
    cases: Query<{ data: ReviewCaseView[] }>
    done: null | "saved" | "queued" | "decided"
    busy: boolean
    error: unknown
    saveScopes(list: StockScopeInputView[]): void
    runNow(): void
    decide(
      id: string,
      readRun: string,
      decision: "accept" | "request_correction",
      reason: string
    ): void
  }
  t: Translate
  locale: string
  canManage: boolean
  /** Provider keys of the pair's source and target; labels name these systems. */
  providers?: { source: string; target: string }
}) {
  const name = (p: string) =>
    raw.has && !raw.has(`provider.${p}`) ? p : raw(`provider.${p}`)
  const names = {
    source: name(providers.source),
    target: name(providers.target),
  }
  // every label may name the systems: `{source}` / `{target}` are always filled
  const t: Translate = Object.assign(
    (key: string, values?: Record<string, string | number>) =>
      raw(key, { ...names, ...values }),
    { has: raw.has && ((key: string) => raw.has?.(key) ?? false) }
  )
  const when = (iso: string) =>
    new Intl.DateTimeFormat(locale, {
      dateStyle: "medium",
      timeStyle: "short",
    }).format(new Date(iso))
  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone
  const head = s.checks.data?.data[0]
  const check = s.latest.data?.data
  const failed = (q: Query<unknown>) => (
    <Notice
      variant="error"
      title={t("loadError")}
      action={
        <Button variant="outline" size="lg" onClick={() => void q.refetch()}>
          {t("retry")}
        </Button>
      }
    >
      {stockErrorText(t, q.error)}
    </Notice>
  )
  return (
    <div className="flex min-w-0 flex-col gap-6">
      <Notice variant="info" title={t("verifiedNote")}>
        {providers.target === "netsuite"
          ? t("netsuiteNote")
          : providers.target === "zoho_inventory"
            ? t("zohoNote")
            : null}
      </Notice>
      {s.done ? <Notice variant="success" title={t(`done.${s.done}`)} /> : null}
      {s.error ? (
        <Notice variant="error" title={t("actionError")}>
          {stockErrorText(t, s.error)}
        </Notice>
      ) : null}

      <section
        aria-labelledby="stock-scopes-title"
        className="flex min-w-0 flex-col gap-3"
      >
        <h2 id="stock-scopes-title" className="text-lg font-semibold">
          {t("scopesTitle")}
        </h2>
        <p className="text-sm text-muted-foreground">{t("scopesIntro")}</p>
        {s.scopes.isPending ? (
          <Skeleton className="h-24" />
        ) : s.scopes.isError ? (
          failed(s.scopes)
        ) : (
          <StockScopeForm
            key={JSON.stringify(s.scopes.data?.data ?? [])}
            t={t}
            scopes={s.scopes.data?.data ?? []}
            canManage={canManage}
            busy={s.busy}
            onSave={s.saveScopes}
          />
        )}
      </section>

      <section
        aria-labelledby="stock-check-title"
        className="flex min-w-0 flex-col gap-3"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 id="stock-check-title" className="text-lg font-semibold">
            {t("checkTitle")}
          </h2>
          <Button
            size="lg"
            className="min-h-11"
            disabled={s.busy}
            onClick={s.runNow}
          >
            {t("runNow")}
          </Button>
        </div>
        {s.checks.isPending ? (
          <Skeleton className="h-24" />
        ) : s.checks.isError ? (
          failed(s.checks)
        ) : !head ? (
          <EmptyState title={t("noChecks")} description={t("noChecksHint")} />
        ) : (
          <>
            <p className="text-sm text-muted-foreground">
              {t("asOf", { when: when(head.created_at) })} ·{" "}
              {t("timeZone", { zone })} · {t("definition")} ·{" "}
              {t("freshness", { minutes: head.freshness_minutes })}
            </p>
            {head.status === "running" ? (
              <Notice variant="info" title={t("running")} />
            ) : head.status === "failed" ? (
              <Notice variant="warning" title={t("failed")}>
                {word(t, "category", head.error_category ?? "unknown")}
              </Notice>
            ) : null}
            <div
              role="group"
              aria-label={t("filter")}
              className="flex flex-wrap gap-2"
            >
              {[null, ...STOCK_RESULTS].map((r) => (
                <Button
                  key={r ?? "all"}
                  size="sm"
                  className="min-h-11 min-w-11"
                  variant={s.result === r ? "secondary" : "outline"}
                  aria-pressed={s.result === r}
                  onClick={() => s.setResult(r)}
                >
                  {r
                    ? `${word(t, "result", r)} (${head.counts[r] ?? 0})`
                    : t("all")}
                </Button>
              ))}
            </div>
            {s.latest.isPending ? (
              <Skeleton className="h-40" />
            ) : s.latest.isError || !check ? (
              failed(s.latest)
            ) : (check.lines ?? []).length === 0 ? (
              <EmptyState title={t("noLines")} description={t("noLinesHint")} />
            ) : (
              <StockCheckTable
                t={t}
                locale={locale}
                lines={check.lines ?? []}
                cases={s.cases.data?.data ?? []}
                busy={s.busy}
                onDecide={(c, decision, reason) =>
                  s.decide(c.id, c.read_run_id, decision, reason)
                }
              />
            )}
          </>
        )}
      </section>
    </div>
  )
}
