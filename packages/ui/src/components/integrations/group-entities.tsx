"use client"

import * as React from "react"

import { Badge } from "../badge"
import { Button } from "../button"
import { EmptyState } from "../empty-state"
import { Input } from "../input"
import { Label } from "../label"
import { Notice } from "../notice"
import { Skeleton } from "../skeleton"
import { intercompanyErrorText } from "./intercompany"
import type {
  CounterpartyView,
  EntityView,
  Translate,
} from "./intercompany-types"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
}

type Connection = { id: string; provider: string; label: string }

export type EntityDraft = Omit<EntityView, "id" | "provider"> & { id?: string }
export type CounterpartyDraft = Omit<CounterpartyView, "id">

/** What the group entities screen needs from its hook (`useGroupEntitiesScreen`). */
export type GroupEntitiesState = {
  entities: Query<{ data: EntityView[] }>
  connections: Query<{ data: Connection[] }>
  saving: boolean
  saveError: unknown
  saved: boolean
  save(rows: EntityDraft[], done?: () => void): void
  selected: string | null
  select(id: string | null): void
  counterparties: Query<{ data: CounterpartyView[] }>
  savingCounterparties: boolean
  counterpartiesError: unknown
  counterpartiesSaved: boolean
  saveCounterparties(rows: CounterpartyDraft[]): void
}

const field = "min-h-11 rounded-md border bg-background px-3"

/** Y1 registry (Office settings): legal entities and how each appears in another's books. */
export function GroupEntitiesScreen({
  s,
  t,
}: {
  s: GroupEntitiesState
  t: Translate
}) {
  const [rows, setRows] = React.useState<EntityDraft[] | null>(null)
  const loaded = s.entities.data?.data
  if (s.entities.isPending || s.connections.isPending)
    return <Skeleton className="h-24 w-full" />
  if (s.entities.isError)
    return (
      <Notice
        variant="error"
        title={intercompanyErrorText(t, s.entities.error)}
      />
    )
  const conns = s.connections.data?.data ?? []
  if (conns.length === 0)
    return (
      <EmptyState
        title={t("entities.noConnections")}
        description={t("entities.noConnectionsBody")}
      />
    )
  // Edits start from the saved registry; provider comes from the connection, never sent.
  const list: EntityDraft[] =
    rows ??
    (loaded ?? []).map((e) => ({
      id: e.id,
      connection_id: e.connection_id,
      scope_ref: e.scope_ref,
      legal_name: e.legal_name,
      functional_currency_ref: e.functional_currency_ref,
      status: e.status,
    }))
  const set = (i: number, patch: Partial<EntityDraft>) =>
    setRows(list.map((r, j) => (j === i ? { ...r, ...patch } : r)))
  return (
    <div className="flex flex-col gap-4">
      <p className="text-sm text-muted-foreground">{t("entities.intro")}</p>
      <ul className="flex flex-col gap-3">
        {list.map((r, i) => (
          <li
            key={r.id ?? `new-${i}`}
            className="grid gap-2 rounded-lg border p-3 sm:grid-cols-5 sm:items-end"
          >
            <div className="flex min-w-0 flex-col gap-1">
              <Label htmlFor={`e-conn-${i}`}>{t("entities.connection")}</Label>
              <select
                id={`e-conn-${i}`}
                className={field}
                value={r.connection_id}
                onChange={(e) => set(i, { connection_id: e.target.value })}
              >
                {conns.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.label} ({c.provider})
                  </option>
                ))}
              </select>
            </div>
            <div className="flex min-w-0 flex-col gap-1">
              <Label htmlFor={`e-scope-${i}`}>{t("entities.scope")}</Label>
              <Input
                id={`e-scope-${i}`}
                className="min-h-11"
                value={r.scope_ref}
                onChange={(e) => set(i, { scope_ref: e.target.value })}
              />
            </div>
            <div className="flex min-w-0 flex-col gap-1">
              <Label htmlFor={`e-name-${i}`}>{t("entities.name")}</Label>
              <Input
                id={`e-name-${i}`}
                className="min-h-11"
                value={r.legal_name}
                onChange={(e) => set(i, { legal_name: e.target.value })}
              />
            </div>
            <div className="flex min-w-0 flex-col gap-1">
              <Label htmlFor={`e-cur-${i}`}>{t("entities.currency")}</Label>
              <Input
                id={`e-cur-${i}`}
                className="min-h-11"
                value={r.functional_currency_ref}
                onChange={(e) =>
                  set(i, { functional_currency_ref: e.target.value })
                }
              />
            </div>
            <div className="flex flex-wrap gap-2">
              <Button
                type="button"
                variant="outline"
                className="min-h-11"
                onClick={() =>
                  set(i, {
                    status: r.status === "active" ? "paused" : "active",
                  })
                }
              >
                {r.status === "active"
                  ? t("entities.pause")
                  : t("entities.resume")}
              </Button>
              {r.id && (
                <Button
                  type="button"
                  variant="outline"
                  className="min-h-11"
                  onClick={() => s.select(r.id!)}
                >
                  {t("entities.counterparties")}
                </Button>
              )}
              <Button
                type="button"
                variant="ghost"
                className="min-h-11"
                onClick={() => setRows(list.filter((_, j) => j !== i))}
              >
                {t("entities.remove")}
              </Button>
            </div>
          </li>
        ))}
      </ul>
      <div className="flex flex-wrap gap-2">
        <Button
          type="button"
          variant="outline"
          className="min-h-11"
          onClick={() =>
            setRows([
              ...list,
              {
                connection_id: conns[0]?.id ?? "",
                scope_ref: "",
                legal_name: "",
                functional_currency_ref: "",
                status: "active",
              },
            ])
          }
        >
          {t("entities.add")}
        </Button>
        <Button
          type="button"
          className="min-h-11"
          disabled={s.saving}
          onClick={() => s.save(list, () => setRows(null))}
        >
          {t("entities.save")}
        </Button>
      </div>
      {s.saveError ? (
        <Notice variant="error" title={intercompanyErrorText(t, s.saveError)} />
      ) : null}
      {s.saved && !s.saveError ? (
        <Notice variant="success" title={t("entities.saved")} />
      ) : null}
      {s.selected && loaded && (
        <Counterparties
          key={s.selected}
          s={s}
          t={t}
          entity={loaded.find((e) => e.id === s.selected)}
          all={loaded}
        />
      )}
    </div>
  )
}

function Counterparties({
  s,
  t,
  entity,
  all,
}: {
  s: GroupEntitiesState
  t: Translate
  entity?: EntityView
  all: EntityView[]
}) {
  const [rows, setRows] = React.useState<CounterpartyDraft[] | null>(null)
  const data = s.counterparties.data?.data
  if (!entity) return null
  const others = all.filter((e) => e.id !== entity.id)
  const first = others[0]
  const list: CounterpartyDraft[] =
    rows ??
    (data ?? []).map((c) => ({
      counterparty_entity_id: c.counterparty_entity_id,
      partner_ext_id: c.partner_ext_id,
      receivable_account_ref: c.receivable_account_ref,
      payable_account_ref: c.payable_account_ref,
    }))
  const set = (i: number, patch: Partial<CounterpartyDraft>) =>
    setRows(list.map((r, j) => (j === i ? { ...r, ...patch } : r)))
  const opt = (v: string) => (v.trim() === "" ? null : v)
  return (
    <section
      className="flex flex-col gap-3 rounded-lg border p-3"
      aria-label={t("entities.counterparties")}
    >
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="min-w-0 font-semibold break-words">
          {t("entities.inBooks", { name: entity.legal_name })}
        </h2>
        <Badge variant="outline">{entity.provider}</Badge>
      </div>
      {s.counterparties.isPending ? (
        <Skeleton className="h-16 w-full" />
      ) : (
        <ul className="flex flex-col gap-2">
          {list.map((r, i) => (
            <li key={i} className="grid gap-2 sm:grid-cols-5 sm:items-end">
              <div className="flex min-w-0 flex-col gap-1">
                <Label htmlFor={`c-ent-${i}`}>
                  {t("entities.counterparty")}
                </Label>
                <select
                  id={`c-ent-${i}`}
                  className={field}
                  value={r.counterparty_entity_id}
                  onChange={(e) =>
                    set(i, { counterparty_entity_id: e.target.value })
                  }
                >
                  {others.map((o) => (
                    <option key={o.id} value={o.id}>
                      {o.legal_name}
                    </option>
                  ))}
                </select>
              </div>
              <div className="flex min-w-0 flex-col gap-1">
                <Label htmlFor={`c-p-${i}`}>{t("entities.partner")}</Label>
                <Input
                  id={`c-p-${i}`}
                  className="min-h-11"
                  value={r.partner_ext_id}
                  onChange={(e) => set(i, { partner_ext_id: e.target.value })}
                />
              </div>
              <div className="flex min-w-0 flex-col gap-1">
                <Label htmlFor={`c-r-${i}`}>{t("entities.receivable")}</Label>
                <Input
                  id={`c-r-${i}`}
                  className="min-h-11"
                  value={r.receivable_account_ref ?? ""}
                  onChange={(e) =>
                    set(i, { receivable_account_ref: opt(e.target.value) })
                  }
                />
              </div>
              <div className="flex min-w-0 flex-col gap-1">
                <Label htmlFor={`c-y-${i}`}>{t("entities.payable")}</Label>
                <Input
                  id={`c-y-${i}`}
                  className="min-h-11"
                  value={r.payable_account_ref ?? ""}
                  onChange={(e) =>
                    set(i, { payable_account_ref: opt(e.target.value) })
                  }
                />
              </div>
              <Button
                type="button"
                variant="ghost"
                className="min-h-11"
                onClick={() => setRows(list.filter((_, j) => j !== i))}
              >
                {t("entities.remove")}
              </Button>
            </li>
          ))}
        </ul>
      )}
      <div className="flex flex-wrap gap-2">
        {first && (
          <Button
            type="button"
            variant="outline"
            className="min-h-11"
            onClick={() =>
              setRows([
                ...list,
                {
                  counterparty_entity_id: first.id,
                  partner_ext_id: "",
                  receivable_account_ref: null,
                  payable_account_ref: null,
                },
              ])
            }
          >
            {t("entities.addCounterparty")}
          </Button>
        )}
        <Button
          type="button"
          className="min-h-11"
          disabled={s.savingCounterparties}
          onClick={() => s.saveCounterparties(list)}
        >
          {t("entities.save")}
        </Button>
      </div>
      {s.counterpartiesError ? (
        <Notice
          variant="error"
          title={intercompanyErrorText(t, s.counterpartiesError)}
        />
      ) : null}
      {s.counterpartiesSaved && !s.counterpartiesError ? (
        <Notice variant="success" title={t("entities.saved")} />
      ) : null}
    </section>
  )
}
