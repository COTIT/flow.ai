"use client"

import * as React from "react"

import { Badge } from "../badge"
import { Button } from "../button"
import { ConfirmDialog } from "../confirm-dialog"
import { EmptyState } from "../empty-state"
import { Input } from "../input"
import { Label } from "../label"
import { Notice } from "../notice"
import { Skeleton } from "../skeleton"
import type {
  BankCaseView,
  BankEntityView,
  Translate,
} from "./bank-changes-types"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
}

/** What the call-back form sends. */
export type BankCallbackInput = {
  called_at: string
  contact_name: string
  outcome: string
  note?: string
}

/** What the bank-changes screen needs from its hook (`useBankChangesScreen`). */
export type BankChangesState = {
  cases: Query<{ data: BankCaseView[] }>
  entities: Query<{ data: BankEntityView[] }>
  recording: string | null
  recordError: unknown
  recorded: string | null
  recordFor: string | null
  record(id: string, body: BankCallbackInput): void
  closing: string | null
  closeError: unknown
  closeFor: string | null
  close(id: string, readRun: string, reason: string): void
}

const OUTCOMES = ["confirmed", "refused", "no_answer"] as const

/** Readable text for an API error; raw codes never show (contracts §16.13). */
export function bankChangesErrorText(t: Translate, error: unknown) {
  const r = (
    error as {
      response?: { status?: number; data?: { code?: string; message?: string } }
    } | null
  )?.response
  const code = r?.data?.code
  if (code && t.has?.(`error.${code}`) !== false) return t(`error.${code}`)
  if (r?.status === 422 && r.data?.message) return r.data.message
  if (r?.status === 404) return t("error.notFound")
  if (r?.status === 403) return t("error.forbidden")
  return t("error.unknown")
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

/** `datetime-local` value of now, in the browser's own zone. */
function nowLocal() {
  const d = new Date()
  d.setSeconds(0, 0)
  return new Date(d.getTime() - d.getTimezoneOffset() * 60_000)
    .toISOString()
    .slice(0, 16)
}

/** WF-18 (Office): vendor bank details changed in an ERP; close each change with a call-back. */
export function BankChangesScreen({
  s,
  t,
  locale,
}: {
  s: BankChangesState
  t: Translate
  locale: string
}) {
  const cases = s.cases.data?.data ?? []
  const names = new Map(
    (s.entities.data?.data ?? []).map((e) => [e.id, e.legal_name])
  )
  const name = (id: string | null) =>
    (id && names.get(id)) || t("unknownEntity")
  const open = cases.filter((c) => c.status === "open").length
  return (
    <div className="flex flex-col gap-4">
      <p className="text-sm text-muted-foreground">{t("hint")}</p>
      {s.cases.isPending ? (
        <Skeleton className="h-24 w-full" />
      ) : s.cases.isError ? (
        <Notice
          variant="error"
          title={bankChangesErrorText(t, s.cases.error)}
        />
      ) : cases.length === 0 ? (
        <EmptyState title={t("empty.title")} description={t("empty.body")} />
      ) : (
        <>
          {open > 0 ? (
            <Notice
              variant="warning"
              title={t("openCount", { n: String(open) })}
            >
              {t("doNotPay")}
            </Notice>
          ) : (
            <Notice variant="success" title={t("allClosed")} />
          )}
          <ul className="flex flex-col gap-3" aria-label={t("listLabel")}>
            {cases.map((c) => (
              <CaseCard
                key={c.id}
                c={c}
                s={s}
                t={t}
                locale={locale}
                name={name}
              />
            ))}
          </ul>
        </>
      )}
      <p className="text-xs text-muted-foreground">{t("wording")}</p>
    </div>
  )
}

function CaseCard({
  c,
  s,
  t,
  locale,
  name,
}: {
  c: BankCaseView
  s: BankChangesState
  t: Translate
  locale: string
  name: (id: string | null) => string
}) {
  const ev = c.evidence
  const title = c.title ?? ev.vendor_label ?? name(c.entity_id)
  const headingId = `bank-case-${c.id}`
  return (
    <li
      className="flex flex-col gap-3 rounded-lg border p-3 text-sm"
      aria-labelledby={headingId}
    >
      <div className="flex flex-wrap items-center gap-2">
        <h2 id={headingId} className="min-w-0 flex-1 font-semibold break-words">
          {title}
        </h2>
        <Badge variant={c.status === "open" ? "destructive" : "secondary"}>
          {word(t, "status", c.status)}
        </Badge>
      </div>
      <p>
        {t("change", {
          entity: name(c.entity_id),
          before: ev.before_last4,
          after: ev.after_last4,
        })}
      </p>
      {ev.others.length > 0 ? (
        <ul className="flex flex-col gap-1" aria-label={t("othersLabel")}>
          {ev.others.map((o) => (
            <li
              key={`${o.entity_id}-${o.last4}`}
              className="break-words text-muted-foreground"
            >
              {t("other", { entity: name(o.entity_id), last4: o.last4 })}
            </li>
          ))}
        </ul>
      ) : (
        <p className="text-muted-foreground">{t("noOthers")}</p>
      )}
      <p className="text-xs text-muted-foreground">
        {t("seen", { when: when(locale, c.created_at) })}
      </p>
      <section
        className="flex flex-col gap-2"
        aria-label={t("callbacks.title")}
      >
        <h3 className="font-medium">{t("callbacks.title")}</h3>
        {ev.callbacks.length === 0 ? (
          <p className="text-muted-foreground">{t("callbacks.none")}</p>
        ) : (
          <ul className="flex flex-col gap-1">
            {ev.callbacks.map((cb, i) => (
              <li key={`${cb.called_at}-${i}`} className="break-words">
                {t("callbacks.line", {
                  who: cb.recorded_by.name ?? t("callbacks.someone"),
                  contact: cb.contact_name,
                  when: when(locale, cb.called_at),
                  outcome: word(t, "outcome", cb.outcome),
                })}
              </li>
            ))}
          </ul>
        )}
      </section>
      {c.status === "open" && <Actions c={c} s={s} t={t} />}
    </li>
  )
}

function Actions({
  c,
  s,
  t,
}: {
  c: BankCaseView
  s: BankChangesState
  t: Translate
}) {
  const [calledAt, setCalledAt] = React.useState(nowLocal)
  const [contact, setContact] = React.useState("")
  const [outcome, setOutcome] = React.useState<string>("confirmed")
  const [note, setNote] = React.useState("")
  const busy = s.recording === c.id
  const closing = s.closing === c.id
  const id = (f: string) => `${f}-${c.id}`
  return (
    <div className="flex flex-col gap-3">
      <form
        className="flex flex-col gap-2 rounded-md bg-muted/40 p-3"
        aria-label={t("callbacks.form")}
        onSubmit={(e) => {
          e.preventDefault()
          s.record(c.id, {
            called_at: new Date(calledAt).toISOString(),
            contact_name: contact.trim(),
            outcome,
            ...(note.trim() ? { note: note.trim() } : {}),
          })
        }}
      >
        <p className="text-muted-foreground">{t("callbacks.rule")}</p>
        <div className="grid gap-2 sm:grid-cols-3">
          <div className="flex min-w-0 flex-col gap-1">
            <Label htmlFor={id("at")}>{t("callbacks.calledAt")}</Label>
            <Input
              id={id("at")}
              type="datetime-local"
              className="min-h-11"
              value={calledAt}
              onChange={(e) => setCalledAt(e.target.value)}
            />
          </div>
          <div className="flex min-w-0 flex-col gap-1">
            <Label htmlFor={id("who")}>{t("callbacks.contact")}</Label>
            <Input
              id={id("who")}
              className="min-h-11"
              value={contact}
              maxLength={200}
              onChange={(e) => setContact(e.target.value)}
            />
          </div>
          <div className="flex min-w-0 flex-col gap-1">
            <Label htmlFor={id("outcome")}>{t("callbacks.outcome")}</Label>
            <select
              id={id("outcome")}
              value={outcome}
              onChange={(e) => setOutcome(e.target.value)}
              className="min-h-11 rounded-md border bg-background px-3"
            >
              {OUTCOMES.map((o) => (
                <option key={o} value={o}>
                  {word(t, "outcome", o)}
                </option>
              ))}
            </select>
          </div>
        </div>
        <div className="flex min-w-0 flex-col gap-1">
          <Label htmlFor={id("note")}>{t("callbacks.note")}</Label>
          <Input
            id={id("note")}
            className="min-h-11"
            value={note}
            maxLength={2000}
            onChange={(e) => setNote(e.target.value)}
          />
        </div>
        <Button
          type="submit"
          className="min-h-11 self-start"
          focusableWhenDisabled
          disabled={busy || !contact.trim() || !calledAt}
          aria-busy={busy || undefined}
        >
          {busy ? t("callbacks.saving") : t("callbacks.save")}
        </Button>
        {s.recordFor === c.id && s.recordError ? (
          <Notice
            variant="error"
            title={bankChangesErrorText(t, s.recordError)}
          />
        ) : null}
        {s.recorded === c.id ? (
          <Notice variant="success" title={t("callbacks.saved")} />
        ) : null}
      </form>
      <div className="flex flex-col gap-2">
        <ConfirmDialog
          trigger={t("close.button")}
          title={t("close.title")}
          description={t("close.body")}
          confirm={t("close.confirm")}
          cancel={t("close.cancel")}
          destructive={false}
          busy={closing}
          onConfirm={() => s.close(c.id, c.read_run_id, t("close.reason"))}
        />
        {s.closeFor === c.id && s.closeError ? (
          <Notice
            variant="error"
            title={bankChangesErrorText(t, s.closeError)}
          />
        ) : null}
      </div>
    </div>
  )
}
