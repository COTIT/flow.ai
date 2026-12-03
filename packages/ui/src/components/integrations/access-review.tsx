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
import type { EntityView } from "./intercompany-types"
import type {
  AccessRightsInputView,
  AccessRightsView,
  AccessReviewLineView,
  AccessReviewRunView,
  AccessReviewSummaryView,
  PartyView,
  Translate,
} from "./access-review-types"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
}

/** What the access review screen needs from its hook (`useAccessReviewScreen`). */
export type AccessReviewState = {
  rights: Query<{ data: AccessRightsView }>
  entities: Query<{ data: EntityView[] }>
  saving: boolean
  saveError: unknown
  saved: boolean
  save(body: AccessRightsInputView): void
  runs: Query<{ data: AccessReviewSummaryView[] }>
  selected: string | null
  select(id: string): void
  detail: Query<{ data: AccessReviewRunView }>
  people: Query<{ data: PartyView[] }>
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

/** WF-19 (Office): who holds two rights that must not go together, across every ERP. */
export function AccessReviewScreen({
  s,
  t,
  locale,
}: {
  s: AccessReviewState
  t: Translate
  locale: string
}) {
  const run = s.detail.data?.data
  const runs = s.runs.data?.data ?? []
  const busy = s.starting || run?.status === "running"
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-col gap-2 rounded-lg border p-3 sm:flex-row sm:items-center">
        <p className="min-w-0 flex-1 text-sm text-muted-foreground">
          {t("hint")}
        </p>
        <Button
          className="min-h-11"
          focusableWhenDisabled
          disabled={busy}
          aria-busy={busy || undefined}
          onClick={() => s.start()}
        >
          {s.starting ? t("checking") : t("check")}
        </Button>
      </div>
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
      <People s={s} t={t} />
      <RightsEditor s={s} t={t} />
      <p className="text-xs text-muted-foreground">{t("wording")}</p>
    </div>
  )
}

function RunView({
  run,
  t,
  locale,
}: {
  run: AccessReviewRunView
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
      {run.ns_roles_label && (
        <Notice variant="warning" title={t("nsUnverified")} />
      )}
      {run.status === "running" ? (
        <Notice variant="info" title={t("running")} />
      ) : run.lines.length > 0 ? (
        <Notice
          variant="warning"
          title={t("conflicts", { n: String(run.lines.length) })}
        >
          {t("noChange")}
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
      {run.lines.length > 0 && (
        <ul className="flex flex-col gap-2" aria-label={t("lines")}>
          {run.lines.map((l) => (
            <Line
              key={`${l.person_party_id}-${l.rule_id}`}
              l={l}
              t={t}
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
  name,
}: {
  l: AccessReviewLineView
  t: Translate
  name: (id: string) => string
}) {
  return (
    <li className="flex flex-col gap-2 rounded-lg border p-3 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <span className="min-w-0 flex-1 font-medium break-words">
          {l.person_label} · {l.rule_label}
        </span>
        {l.case_id && <Badge variant="outline">{t("caseOpen")}</Badge>}
      </div>
      <ul className="flex flex-col gap-1">
        {l.grants.map((g) => (
          <li
            key={`${g.entity_id}-${g.user_ext_id}-${g.grant_ext_id}`}
            className="break-words text-muted-foreground"
          >
            {t("grant", {
              entity: name(g.entity_id),
              group: g.grant_ext_id,
              user: g.user_ext_id,
            })}
          </li>
        ))}
      </ul>
    </li>
  )
}

function People({ s, t }: { s: AccessReviewState; t: Translate }) {
  const [rejecting, setRejecting] = React.useState<string | null>(null)
  const [reason, setReason] = React.useState("")
  const rows = s.people.data?.data ?? []
  return (
    <section className="flex flex-col gap-2" aria-label={t("links.title")}>
      <h2 className="font-semibold">{t("links.title")}</h2>
      <p className="text-sm text-muted-foreground">{t("links.intro")}</p>
      {s.decideError ? (
        <Notice variant="error" live title={errorText(t, s.decideError)} />
      ) : null}
      {s.people.isPending ? (
        <Skeleton className="h-16 w-full" />
      ) : s.people.isError ? (
        <Notice variant="error" title={errorText(t, s.people.error)} />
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
                            focusableWhenDisabled
                            disabled={s.deciding}
                            aria-busy={s.deciding || undefined}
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
                            focusableWhenDisabled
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

type Draft = AccessRightsInputView

/** Server rights → the editable draft (rules name rights by label). */
function toDraft(v: AccessRightsView): Draft {
  const label = (id: string) => v.rights.find((r) => r.id === id)?.label ?? ""
  return {
    rights: v.rights.map((r) => ({ label: r.label, grants: r.grants })),
    rules: v.rules.map((r) => ({
      right_a: label(r.right_a_id),
      right_b: label(r.right_b_id),
      label: r.label,
    })),
  }
}

const select =
  "min-h-11 w-full rounded-lg border bg-background px-2 text-sm sm:w-auto"

function RightsEditor({ s, t }: { s: AccessReviewState; t: Translate }) {
  const server = s.rights.data?.data
  const entities = s.entities.data?.data ?? []
  const [draft, setDraft] = React.useState<Draft | null>(
    server ? toDraft(server) : null
  )
  // a fresh server copy (after load or save) resets the draft, during render
  const [seen, setSeen] = React.useState(server)
  if (server !== seen) {
    setSeen(server)
    setDraft(server ? toDraft(server) : null)
  }
  const set = (f: (d: Draft) => Draft) => setDraft((d) => (d ? f(d) : d))
  const labels = draft?.rights.map((r) => r.label.trim()).filter(Boolean) ?? []
  return (
    <section className="flex flex-col gap-3" aria-label={t("rights.title")}>
      <h2 className="font-semibold">{t("rights.title")}</h2>
      <p className="text-sm text-muted-foreground">{t("rights.intro")}</p>
      {s.rights.isPending || s.entities.isPending ? (
        <Skeleton className="h-24 w-full" />
      ) : s.rights.isError ? (
        <Notice variant="error" title={errorText(t, s.rights.error)} />
      ) : !draft ? null : (
        <form
          className="flex flex-col gap-3"
          onSubmit={(e) => {
            e.preventDefault()
            s.save(draft)
          }}
        >
          {draft.rights.map((r, i) => (
            <fieldset
              key={i}
              className="flex flex-col gap-2 rounded-lg border p-3"
            >
              <Label htmlFor={`right-${i}`}>{t("rights.label")}</Label>
              <div className="flex flex-col gap-2 sm:flex-row">
                <Input
                  id={`right-${i}`}
                  className="min-h-11"
                  value={r.label}
                  onChange={(e) =>
                    set((d) => ({
                      ...d,
                      rights: d.rights.map((x, k) =>
                        k === i ? { ...x, label: e.target.value } : x
                      ),
                    }))
                  }
                />
                <Button
                  type="button"
                  variant="outline"
                  className="min-h-11"
                  onClick={() =>
                    set((d) => ({
                      ...d,
                      rights: d.rights.filter((_, k) => k !== i),
                    }))
                  }
                >
                  {t("rights.remove")}
                </Button>
              </div>
              {r.grants.map((g, j) => (
                <div key={j} className="flex flex-col gap-2 sm:flex-row">
                  <Label htmlFor={`ent-${i}-${j}`} className="sr-only">
                    {t("rights.entity")}
                  </Label>
                  <select
                    id={`ent-${i}-${j}`}
                    className={select}
                    value={g.entity_id}
                    onChange={(e) =>
                      set((d) => ({
                        ...d,
                        rights: d.rights.map((x, k) =>
                          k === i
                            ? {
                                ...x,
                                grants: x.grants.map((y, m) =>
                                  m === j
                                    ? { ...y, entity_id: e.target.value }
                                    : y
                                ),
                              }
                            : x
                        ),
                      }))
                    }
                  >
                    {entities.map((en) => (
                      <option key={en.id} value={en.id}>
                        {en.legal_name}
                      </option>
                    ))}
                  </select>
                  <Label htmlFor={`grp-${i}-${j}`} className="sr-only">
                    {t("rights.group")}
                  </Label>
                  <Input
                    id={`grp-${i}-${j}`}
                    className="min-h-11"
                    placeholder={t("rights.group")}
                    value={g.grant_ext_id}
                    onChange={(e) =>
                      set((d) => ({
                        ...d,
                        rights: d.rights.map((x, k) =>
                          k === i
                            ? {
                                ...x,
                                grants: x.grants.map((y, m) =>
                                  m === j
                                    ? { ...y, grant_ext_id: e.target.value }
                                    : y
                                ),
                              }
                            : x
                        ),
                      }))
                    }
                  />
                </div>
              ))}
              {entities.length > 0 && (
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  className="min-h-11 self-start"
                  onClick={() =>
                    set((d) => ({
                      ...d,
                      rights: d.rights.map((x, k) =>
                        k === i
                          ? {
                              ...x,
                              grants: [
                                ...x.grants,
                                {
                                  entity_id: entities[0]!.id,
                                  grant_ext_id: "",
                                },
                              ],
                            }
                          : x
                      ),
                    }))
                  }
                >
                  {t("rights.addGroup")}
                </Button>
              )}
            </fieldset>
          ))}
          <Button
            type="button"
            variant="outline"
            className="min-h-11 self-start"
            onClick={() =>
              set((d) => ({
                ...d,
                rights: [...d.rights, { label: "", grants: [] }],
              }))
            }
          >
            {t("rights.add")}
          </Button>
          <h3 className="font-medium">{t("rules.title")}</h3>
          {draft.rules.map((r, i) => (
            <div
              key={i}
              className="flex flex-col gap-2 rounded-lg border p-3 sm:flex-row sm:items-center"
            >
              {(["right_a", "right_b"] as const).map((side) => (
                <React.Fragment key={side}>
                  <Label htmlFor={`${side}-${i}`} className="sr-only">
                    {t(`rules.${side}`)}
                  </Label>
                  <select
                    id={`${side}-${i}`}
                    className={select}
                    value={r[side]}
                    onChange={(e) =>
                      set((d) => ({
                        ...d,
                        rules: d.rules.map((x, k) =>
                          k === i ? { ...x, [side]: e.target.value } : x
                        ),
                      }))
                    }
                  >
                    <option value="">{t(`rules.${side}`)}</option>
                    {labels.map((l) => (
                      <option key={l} value={l}>
                        {l}
                      </option>
                    ))}
                  </select>
                </React.Fragment>
              ))}
              <Label htmlFor={`rule-${i}`} className="sr-only">
                {t("rules.label")}
              </Label>
              <Input
                id={`rule-${i}`}
                className="min-h-11"
                placeholder={t("rules.label")}
                value={r.label}
                onChange={(e) =>
                  set((d) => ({
                    ...d,
                    rules: d.rules.map((x, k) =>
                      k === i ? { ...x, label: e.target.value } : x
                    ),
                  }))
                }
              />
              <Button
                type="button"
                variant="outline"
                className="min-h-11"
                onClick={() =>
                  set((d) => ({
                    ...d,
                    rules: d.rules.filter((_, k) => k !== i),
                  }))
                }
              >
                {t("rules.remove")}
              </Button>
            </div>
          ))}
          {labels.length >= 2 && (
            <Button
              type="button"
              variant="outline"
              className="min-h-11 self-start"
              onClick={() =>
                set((d) => ({
                  ...d,
                  rules: [...d.rules, { right_a: "", right_b: "", label: "" }],
                }))
              }
            >
              {t("rules.add")}
            </Button>
          )}
          {s.saveError ? (
            <Notice variant="error" live title={errorText(t, s.saveError)} />
          ) : s.saved ? (
            <Notice variant="success" live title={t("rights.saved")} />
          ) : null}
          <Button
            type="submit"
            className="min-h-11 self-start"
            focusableWhenDisabled
            disabled={s.saving}
            aria-busy={s.saving || undefined}
          >
            {s.saving ? t("rights.saving") : t("rights.save")}
          </Button>
        </form>
      )}
    </section>
  )
}
