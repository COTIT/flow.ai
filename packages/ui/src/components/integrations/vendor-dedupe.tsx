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
  PartyView,
  Translate,
  VendorDedupeCandidateView,
  VendorDedupeRunView,
  VendorDedupeSummaryView,
} from "./vendor-dedupe-types"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
}

/** What the group vendors screen needs from its hook (`useVendorDedupeScreen`). */
export type VendorDedupeState = {
  runs: Query<{ data: VendorDedupeSummaryView[] }>
  selected: string | null
  select(id: string): void
  detail: Query<{ data: VendorDedupeRunView }>
  vendors: Query<{ data: PartyView[] }>
  starting: boolean
  startError: unknown
  start(): void
  deciding: boolean
  decideError: unknown
  decide(
    party: string,
    link: string,
    extId: string,
    decision: "confirm" | "reject",
    reason?: string
  ): void
}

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

/** WF-14 (Office): one supplier in every ERP, and the same supplier bill booked twice. */
export function VendorDedupeScreen({
  s,
  t,
  locale,
}: {
  s: VendorDedupeState
  t: Translate
  locale: string
}) {
  const run = s.detail.data?.data
  const runs = s.runs.data?.data ?? []
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-col gap-2 rounded-lg border p-3 sm:flex-row sm:items-center">
        <p className="min-w-0 flex-1 text-sm text-muted-foreground">
          {t("hint")}
        </p>
        <Button
          className="min-h-11"
          disabled={s.starting || run?.status === "running"}
          onClick={() => s.start()}
        >
          {s.starting ? t("checking") : t("check")}
        </Button>
      </div>
      {s.startError ? (
        <Notice variant="error" title={errorText(t, s.startError)} />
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
              {when(locale, r.created_at)}
            </Button>
          ))}
        </div>
      )}
      {s.selected && s.detail.isPending && <Skeleton className="h-40 w-full" />}
      {s.detail.isError && (
        <Notice variant="error" title={errorText(t, s.detail.error)} />
      )}
      {run && <RunView run={run} t={t} locale={locale} />}
      <Vendors s={s} t={t} />
      <p className="text-xs text-muted-foreground">{t("wording")}</p>
    </div>
  )
}

function RunView({
  run,
  t,
  locale,
}: {
  run: VendorDedupeRunView
  t: Translate
  locale: string
}) {
  const name = (id: string) =>
    run.sources.find((x) => x.entity_id === id)?.entity_label ?? id
  return (
    <section className="flex flex-col gap-3" aria-label={t("resultLabel")}>
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="min-w-0 font-semibold break-words">
          {t("resultLabel")}
        </h2>
        <Badge variant={run.status === "failed" ? "destructive" : "outline"}>
          {word(t, "status", run.status)}
        </Badge>
      </div>
      <EntityAge sources={run.sources} t={t} locale={locale} />
      {run.status === "running" ? (
        <Notice variant="info" title={t("running")} />
      ) : run.candidates.length > 0 ? (
        <Notice
          variant="warning"
          title={t("duplicates", { n: String(run.candidates.length) })}
        >
          {t("noBlock")}
        </Notice>
      ) : run.status !== "failed" ? (
        <Notice variant="success" title={t("clean")} />
      ) : null}
      {run.status !== "running" && run.suggested_links > 0 && (
        <Notice
          variant="info"
          title={t("toConfirm", { n: String(run.suggested_links) })}
        />
      )}
      {run.candidates.length > 0 && (
        <ul className="flex flex-col gap-2" aria-label={t("candidates")}>
          {run.candidates.map((c) => (
            <Candidate
              key={`${c.vendor_party_id}-${c.normalized_ref}-${c.currency_ref}-${c.amount}`}
              c={c}
              t={t}
              name={name}
            />
          ))}
        </ul>
      )}
    </section>
  )
}

function Candidate({
  c,
  t,
  name,
}: {
  c: VendorDedupeCandidateView
  t: Translate
  name: (id: string) => string
}) {
  return (
    <li className="flex flex-col gap-2 rounded-lg border p-3 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <span className="min-w-0 flex-1 font-medium break-words">
          {c.vendor_label} · {c.normalized_ref}
        </span>
        <span className="tabular-nums">
          {c.amount} {c.currency_ref}
        </span>
        {c.case_id && <Badge variant="outline">{t("caseOpen")}</Badge>}
      </div>
      <ul className="flex flex-col gap-1">
        {c.bills.map((b) => (
          <li key={b.record_id} className="break-words text-muted-foreground">
            {name(b.entity_id)} · {b.label}
          </li>
        ))}
      </ul>
    </li>
  )
}

function Vendors({ s, t }: { s: VendorDedupeState; t: Translate }) {
  const [rejecting, setRejecting] = React.useState<string | null>(null)
  const [reason, setReason] = React.useState("")
  const rows = s.vendors.data?.data ?? []
  return (
    <section className="flex flex-col gap-2" aria-label={t("links.title")}>
      <h2 className="font-semibold">{t("links.title")}</h2>
      <p className="text-sm text-muted-foreground">{t("links.intro")}</p>
      {s.decideError ? (
        <Notice variant="error" title={errorText(t, s.decideError)} />
      ) : null}
      {s.vendors.isPending ? (
        <Skeleton className="h-16 w-full" />
      ) : s.vendors.isError ? (
        <Notice variant="error" title={errorText(t, s.vendors.error)} />
      ) : rows.length === 0 ? (
        <p className="text-sm text-muted-foreground">{t("links.none")}</p>
      ) : (
        <ul className="flex flex-col gap-3">
          {rows.map((p) => (
            <li
              key={p.id}
              className="flex flex-col gap-2 rounded-lg border p-3"
            >
              <span className="font-medium break-words">{p.label}</span>
              <ul className="flex flex-col gap-2">
                {p.links
                  .filter((l) => l.status !== "rejected")
                  .map((l) => (
                    <li
                      key={l.id}
                      className="flex flex-col gap-2 text-sm sm:flex-row sm:items-center"
                    >
                      <span className="min-w-0 flex-1 break-words">
                        <span className="font-medium">{l.entity_label}</span> ·{" "}
                        {l.ext_id}
                      </span>
                      <span className="text-muted-foreground">
                        {word(t, "basis", l.match_basis)}
                      </span>
                      <Badge
                        variant={
                          l.status === "confirmed" ? "secondary" : "outline"
                        }
                      >
                        {word(t, "linkStatus", l.status)}
                      </Badge>
                      {l.status === "suggested" && rejecting !== l.id && (
                        <div className="flex gap-2">
                          <Button
                            size="sm"
                            className="min-h-11"
                            disabled={s.deciding}
                            onClick={() =>
                              s.decide(p.id, l.id, l.ext_id, "confirm")
                            }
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
                            s.decide(
                              p.id,
                              l.id,
                              l.ext_id,
                              "reject",
                              reason.trim()
                            )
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
                            className="min-h-11"
                            disabled={!reason.trim() || s.deciding}
                          >
                            {t("links.rejectConfirm")}
                          </Button>
                        </form>
                      )}
                    </li>
                  ))}
              </ul>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
