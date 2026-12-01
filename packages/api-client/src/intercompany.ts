"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import { useIntegrationList } from "./business-approvals"
import {
  groupCounterpartiesGet,
  groupCounterpartiesUpdate,
  groupEntitiesList,
  groupEntitiesUpdate,
} from "./generated/group/group"
import {
  workflowsIcReconRunsCreate,
  workflowsIcReconRunsGet,
  workflowsIcReconRunsList,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * Group entities (Y1) and intercompany reconciliation (WF-09, contracts §16). Amounts and
 * matches come from the API (computed in SQL); these only fetch and send. Callers pass their
 * narrower view types (@verzo/ui integrations/intercompany-types).
 */

type One<T> = { data: T }
type List<T> = { data: T[]; meta: { last_page: number; total: number } }
const ROOT = ["intercompany"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

function useWorkspace() {
  return useSession((s) => s.workspaceId) ?? ""
}

/** Every legal entity of the group. */
export function useGroupEntities<T>() {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "entities"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<One<T[]>>(groupEntitiesList(ws, undefined, signal)),
  })
}

/** The intercompany screen (Office): start a check, pick a run, poll it while running. */
export function useIntercompanyScreen<
  E,
  S extends { group_run_id: string },
  D extends { status: string },
>() {
  const ws = useWorkspace()
  const client = useQueryClient()
  const key = useIdempotencyKey()
  const [selected, setSelected] = React.useState<string | null>(null)
  const entities = useGroupEntities<E>()
  const runs = useQuery({
    queryKey: [...ROOT, ws, "runs"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<List<S>>(workflowsIcReconRunsList(ws, undefined, undefined, signal)),
  })
  const first = runs.data?.data[0]?.group_run_id ?? null
  const current = selected ?? first
  const detail = useQuery({
    queryKey: [...ROOT, ws, "run", current],
    enabled: Boolean(ws && current),
    queryFn: ({ signal }) =>
      as<One<D>>(
        workflowsIcReconRunsGet(ws, current!, undefined, undefined, signal)
      ),
    refetchInterval: (q) =>
      q.state.data?.data.status === "running" ? 2000 : false,
  })
  const start = useMutation({
    mutationFn: (v: { a: string; b: string; end: string }) =>
      as<One<{ group_run_id: string }>>(
        workflowsIcReconRunsCreate(
          ws,
          { entity_id: v.a, counterparty_entity_id: v.b, period_end: v.end },
          key.request
        )
      ),
    onSuccess: (r) => setSelected(r.data.group_run_id),
    onSettled: (_d, error) => {
      key.settle(error)
      return client.invalidateQueries({ queryKey: [...ROOT, ws, "runs"] })
    },
  })
  return {
    entities,
    runs,
    selected: current,
    select: setSelected,
    detail,
    starting: start.isPending,
    startError: start.error,
    start: (a: string, b: string, end: string) => start.mutate({ a, b, end }),
  }
}

/** The group entities settings screen: registry full replace, counterparties per entity. */
export function useGroupEntitiesScreen<E, C, Conn>() {
  const ws = useWorkspace()
  const client = useQueryClient()
  const [selected, setSelected] = React.useState<string | null>(null)
  const entities = useGroupEntities<E>()
  const connections = useIntegrationList<Conn>("connections")
  const counterparties = useQuery({
    queryKey: [...ROOT, ws, "counterparties", selected],
    enabled: Boolean(ws && selected),
    queryFn: ({ signal }) =>
      as<One<C[]>>(groupCounterpartiesGet(ws, selected!, undefined, signal)),
  })
  const save = useMutation({
    mutationFn: (rows: Parameters<typeof groupEntitiesUpdate>[1]["entities"]) =>
      groupEntitiesUpdate(ws, { entities: rows }),
    onSettled: () => client.invalidateQueries({ queryKey: [...ROOT, ws] }),
  })
  const saveCp = useMutation({
    mutationFn: (
      rows: Parameters<typeof groupCounterpartiesUpdate>[2]["counterparties"]
    ) => groupCounterpartiesUpdate(ws, selected!, { counterparties: rows }),
    onSettled: () =>
      client.invalidateQueries({
        queryKey: [...ROOT, ws, "counterparties", selected],
      }),
  })
  return {
    entities,
    connections,
    saving: save.isPending,
    saveError: save.error,
    saved: save.isSuccess,
    /** `done` runs after the registry is saved and read again (new rows have ids then). */
    save: (
      rows: Parameters<typeof groupEntitiesUpdate>[1]["entities"],
      done?: () => void
    ) => save.mutate(rows, { onSuccess: done }),
    selected,
    select: (id: string | null) => {
      setSelected(id)
      saveCp.reset()
    },
    counterparties,
    savingCounterparties: saveCp.isPending,
    counterpartiesError: saveCp.error,
    counterpartiesSaved: saveCp.isSuccess,
    saveCounterparties: (
      rows: Parameters<typeof groupCounterpartiesUpdate>[2]["counterparties"]
    ) => saveCp.mutate(rows),
  }
}
