"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import {
  groupEntitiesList,
  groupInTransitRulesGet,
  groupInTransitRulesUpdate,
} from "./generated/group/group"
import type { InTransitRuleInput } from "./generated/model"
import {
  workflowsInTransitRunsCreate,
  workflowsInTransitRunsGet,
  workflowsInTransitRunsList,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * Intercompany in-transit rules and checks (WF-10, contracts §16). Links, quantities and states
 * come from the API (computed in SQL); these only fetch and send. Callers pass their narrower view
 * types (@verzo/ui integrations/in-transit-types).
 */

type One<T> = { data: T }
type List<T> = { data: T[]; meta: { last_page: number; total: number } }
const ROOT = ["in-transit"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

/** The in-transit screen (Office): rules editor, start a check, poll it, filter lines by state. */
export function useInTransitScreen<
  E extends { id: string },
  R extends { entity_id: string },
  S extends { group_run_id: string },
  D extends { status: string },
>() {
  const ws = useSession((s) => s.workspaceId) ?? ""
  const client = useQueryClient()
  const runKey = useIdempotencyKey()
  const [selected, setSelected] = React.useState<string | null>(null)
  const [state, setState] = React.useState<string | null>(null)
  const entities = useQuery({
    queryKey: [...ROOT, ws, "entities"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<One<E[]>>(groupEntitiesList(ws, undefined, signal)),
  })
  const rules = useQuery({
    queryKey: [...ROOT, ws, "rules"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<One<R[]>>(groupInTransitRulesGet(ws, undefined, signal)),
  })
  const save = useMutation({
    mutationFn: (rows: InTransitRuleInput[]) =>
      groupInTransitRulesUpdate(ws, { rules: rows }),
    onSettled: () =>
      client.invalidateQueries({ queryKey: [...ROOT, ws, "rules"] }),
  })
  const runs = useQuery({
    queryKey: [...ROOT, ws, "runs"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<List<S>>(workflowsInTransitRunsList(ws, undefined, undefined, signal)),
  })
  const current = selected ?? runs.data?.data[0]?.group_run_id ?? null
  const detail = useQuery({
    queryKey: [...ROOT, ws, "run", current, state],
    enabled: Boolean(ws && current),
    queryFn: ({ signal }) =>
      as<One<D>>(
        workflowsInTransitRunsGet(
          ws,
          current!,
          state ? { state } : undefined,
          undefined,
          signal
        )
      ),
    refetchInterval: (q) =>
      q.state.data?.data.status === "running" ? 2000 : false,
  })
  const start = useMutation({
    mutationFn: (v: { entity_id?: string; as_of?: string }) =>
      as<One<{ group_run_id: string }>>(
        workflowsInTransitRunsCreate(ws, v, runKey.request)
      ),
    onSuccess: (r) => {
      setState(null)
      setSelected(r.data.group_run_id)
    },
    onSettled: (_d, error) => {
      runKey.settle(error)
      return client.invalidateQueries({ queryKey: [...ROOT, ws, "runs"] })
    },
  })
  return {
    entities,
    rules,
    saving: save.isPending,
    saved: save.isSuccess,
    saveError: save.error,
    save: (rows: InTransitRuleInput[]) => save.mutate(rows),
    runs,
    selected: current,
    select: (id: string) => {
      setState(null)
      setSelected(id)
    },
    state,
    filter: setState,
    detail,
    starting: start.isPending,
    startError: start.error,
    start: (v: { entity_id?: string; as_of?: string }) => start.mutate(v),
  }
}
