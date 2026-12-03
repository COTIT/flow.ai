"use client"

import * as React from "react"

import { Badge } from "../badge"
import { Button } from "../button"
import { Checkbox } from "../checkbox"
import { ConfirmDialog } from "../confirm-dialog"
import { EmptyState } from "../empty-state"
import { Input } from "../input"
import { Label } from "../label"
import { Notice } from "../notice"
import { Pager } from "../pager"
import { Skeleton } from "../skeleton"
import type {
  ItemEntityView,
  ItemProposalView,
  ItemTargetView,
  Translate,
} from "./item-onboarding-types"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
}

/** A code as text from `itemOnboarding.<group>.<code>`; unknown codes read as `unknown`. */
function word(
  t: Translate,
  group: string,
  code: string,
  values?: Record<string, string>
) {
  const key = `${group}.${code}`
  return t.has && !t.has(key) ? t(`${group}.unknown`, values) : t(key, values)
}

/** API failure as a sentence; raw codes never reach the screen. */
export function itemOnboardingErrorText(t: Translate, error: unknown) {
  const r = (
    error as {
      response?: {
        status?: number
        data?: {
          message?: string
          code?: string
          errors?: Record<string, string[]>
        }
      }
    } | null
  )?.response
  if (r?.data?.code === "proposal_state_changed") return t("error.changed")
  const field = r?.data?.errors && Object.values(r.data.errors)[0]?.[0]
  if (r?.status === 422 && field) return field
  if (r?.status === 422 && r.data?.message) return r.data.message
  if (r?.status === 404) return t("error.notFound")
  if (r?.status === 403) return t("error.forbidden")
  return t("error.unknown")
}

function tone(
  status: string
): "default" | "secondary" | "destructive" | "outline" {
  if (status === "blocked" || status === "failed") return "destructive"
  if (status === "done" || status === "linked") return "secondary"
  if (status === "draft" || status === "pending_approval") return "default"
  return "outline"
}

const erp = (t: Translate, provider: string) => word(t, "provider", provider)

function Target({ x, t }: { x: ItemTargetView; t: Translate }) {
  const code = typeof x.fields.code === "string" ? x.fields.code : ""
  return (
    <li
      className="flex flex-col gap-1 rounded-md border p-3"
      data-testid="item-target"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="min-w-0 font-medium break-words">
          {x.entity_label} · {erp(t, x.provider)}
        </span>
        <Badge variant={tone(x.status)}>{word(t, "target", x.status)}</Badge>
      </div>
      {code ? (
        <p className="text-sm break-words text-muted-foreground">
          {t("code", { code })}
        </p>
      ) : null}
      {x.blocked_reasons.map((r) => (
        <p key={`${r.code}:${r.entity ?? ""}`} className="text-sm">
          {word(t, "reason", r.code, {
            field: word(t, "field", r.entity ?? "unknown"),
            erp: erp(t, x.provider),
          })}
        </p>
      ))}
      {x.status === "pending" && x.result_ext_id ? (
        <p className="text-sm">{t("willLink", { erp: erp(t, x.provider) })}</p>
      ) : null}
      {x.status === "pending" && !x.gate.passed ? (
        <p className="text-sm text-muted-foreground">
          {t("gate", { erp: erp(t, x.provider) })}
        </p>
      ) : null}
      {x.execution?.error_message && x.status === "failed" ? (
        <p className="text-sm break-words">{x.execution.error_message}</p>
      ) : null}
    </li>
  )
}

function Proposal({
  p,
  t,
  busy,
  onSubmit,
  approvalsHref,
}: {
  p: ItemProposalView
  t: Translate
  busy: boolean
  onSubmit(id: string, entities: string[]): void
  approvalsHref?: string
}) {
  const id = React.useId()
  const pending = p.targets.filter((x) => x.status === "pending")
  return (
    <li
      className="flex flex-col gap-3 rounded-lg border p-4"
      data-testid="item-proposal"
      aria-labelledby={`${id}-title`}
    >
      <div className="flex flex-wrap items-start justify-between gap-2">
        <h3 id={`${id}-title`} className="min-w-0 font-medium break-words">
          {p.label}
        </h3>
        <Badge variant={tone(p.status)}>{word(t, "status", p.status)}</Badge>
      </div>
      <ul className="flex flex-col gap-2" aria-label={t("targets")}>
        {p.targets.map((x) => (
          <Target key={x.entity_id} x={x} t={t} />
        ))}
      </ul>
      {p.status === "draft" && pending.length ? (
        <ConfirmDialog
          trigger={t("submit")}
          title={t("confirmTitle", { label: p.label })}
          description={t("confirmBody", {
            entities: pending.map((x) => x.entity_label).join(", "),
          })}
          confirm={t("confirm")}
          cancel={t("cancel")}
          destructive={false}
          busy={busy}
          onConfirm={() =>
            onSubmit(
              p.id,
              pending.map((x) => x.entity_id)
            )
          }
        />
      ) : null}
      {p.status === "pending_approval" ? (
        <Notice variant="info" live={false} title={t("waiting")}>
          {approvalsHref ? (
            <a
              className="inline-flex min-h-11 items-center font-medium underline underline-offset-4"
              href={approvalsHref}
            >
              {t("openApprovals")}
            </a>
          ) : null}
        </Notice>
      ) : null}
    </li>
  )
}

/**
 * New item onboarding (WF-15): one form for an item in several ERPs, a dry-run read per entity,
 * one approval, one create per ERP. Display and collect only: rules live in the API.
 */
export function ItemOnboardingScreen({
  s,
  t,
  approvalsHref,
}: {
  s: {
    entities: Query<{ data: ItemEntityView[] }>
    list: Query<{
      data: ItemProposalView[]
      meta?: { last_page?: number; total?: number }
    }>
    page: number
    setPage(p: number): void
    creating: boolean
    submitting: boolean
    error: unknown
    done: "created" | "submitted" | null
    create(v: {
      label: string
      code: string
      uom?: string
      target_entity_ids: string[]
    }): void
    submit(id: string, entities: string[]): void
  }
  t: Translate
  approvalsHref?: string
}) {
  const id = React.useId()
  const [label, setLabel] = React.useState("")
  const [code, setCode] = React.useState("")
  const [uom, setUom] = React.useState("")
  const [chosen, setChosen] = React.useState<string[]>([])
  const entities = (s.entities.data?.data ?? []).filter(
    (e) => e.status === "active"
  )
  const items = s.list.data?.data ?? []
  const lastPage = s.list.data?.meta?.last_page ?? 1
  const ready = label.trim() && code.trim() && chosen.length > 0
  return (
    <div className="flex flex-col gap-4">
      <Notice variant="info" live={false} title={t("wording")}>
        {t("noPrices")}
      </Notice>
      <form
        aria-label={t("formLabel")}
        className="flex flex-col gap-3 rounded-lg border p-4"
        onSubmit={(e) => {
          e.preventDefault()
          if (!ready || s.creating) return
          s.create({
            label: label.trim(),
            code: code.trim(),
            uom: uom.trim() || undefined,
            target_entity_ids: chosen,
          })
        }}
      >
        <div className="grid gap-3 sm:grid-cols-3">
          <div className="flex flex-col gap-1">
            <Label htmlFor={`${id}-label`}>{t("name")}</Label>
            <Input
              id={`${id}-label`}
              value={label}
              onChange={(e) => setLabel(e.target.value)}
            />
          </div>
          <div className="flex flex-col gap-1">
            <Label htmlFor={`${id}-code`}>{t("codeLabel")}</Label>
            <Input
              id={`${id}-code`}
              value={code}
              onChange={(e) => setCode(e.target.value)}
            />
          </div>
          <div className="flex flex-col gap-1">
            <Label htmlFor={`${id}-uom`}>{t("uom")}</Label>
            <Input
              id={`${id}-uom`}
              value={uom}
              onChange={(e) => setUom(e.target.value)}
            />
          </div>
        </div>
        <fieldset className="flex flex-col gap-2">
          <legend className="text-sm font-medium">{t("entities")}</legend>
          {s.entities.isPending ? (
            <Skeleton className="h-11" />
          ) : entities.length ? (
            entities.map((e) => (
              <label
                key={e.id}
                className="flex min-h-11 items-center gap-2 text-sm"
              >
                <Checkbox
                  checked={chosen.includes(e.id)}
                  onCheckedChange={(on) =>
                    setChosen((c) =>
                      on ? [...c, e.id] : c.filter((x) => x !== e.id)
                    )
                  }
                />
                <span className="min-w-0 break-words">
                  {e.legal_name} · {erp(t, e.provider)}
                </span>
              </label>
            ))
          ) : (
            <p className="text-sm text-muted-foreground">{t("noEntities")}</p>
          )}
        </fieldset>
        <Button
          type="submit"
          size="lg"
          className="min-h-11 self-start px-5"
          focusableWhenDisabled
          disabled={!ready || s.creating}
          aria-busy={s.creating || undefined}
        >
          {s.creating ? t("checking") : t("create")}
        </Button>
      </form>
      <div role="status">
        {s.done ? (
          <Notice variant="success" live={false} title={t(`done.${s.done}`)} />
        ) : null}
      </div>
      {s.error ? (
        <div role="alert">
          <Notice
            variant="error"
            live={false}
            title={itemOnboardingErrorText(t, s.error)}
          />
        </div>
      ) : null}
      <h2 className="text-lg font-semibold">{t("listTitle")}</h2>
      {s.list.isPending ? (
        <div className="flex flex-col gap-2" aria-label={t("loading")}>
          <Skeleton className="h-32" />
        </div>
      ) : s.list.isError ? (
        <Notice
          variant="error"
          title={t("loadError")}
          action={
            <Button
              variant="outline"
              size="lg"
              className="min-h-11"
              onClick={() => void s.list.refetch()}
            >
              {t("retry")}
            </Button>
          }
        >
          {itemOnboardingErrorText(t, s.list.error)}
        </Notice>
      ) : items.length ? (
        <>
          <ul className="flex flex-col gap-3" aria-label={t("listLabel")}>
            {items.map((p) => (
              <Proposal
                key={p.id}
                p={p}
                t={t}
                busy={s.submitting}
                onSubmit={s.submit}
                approvalsHref={approvalsHref}
              />
            ))}
          </ul>
          {lastPage > 1 ? (
            <Pager
              page={s.page}
              lastPage={lastPage}
              summary={t("page", { page: s.page, last: lastPage })}
              previous={t("previous")}
              next={t("next")}
              onPage={s.setPage}
            />
          ) : null}
        </>
      ) : (
        <EmptyState title={t("empty")} description={t("emptyHint")} />
      )}
    </div>
  )
}
