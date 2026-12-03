"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import {
  groupFxTolerancesGet,
  groupFxTolerancesUpdate,
} from "./generated/group/group"
import {
  workflowsFxRatesRunsCreate,
  workflowsFxRatesRunsGet,
  workflowsFxRatesRunsList,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * Exchange-rate check across ERPs (WF-21, contracts §16). Normalised rates, spreads and states
 * come from the API (computed in SQL); these only fetch and send. Callers pass their narrower
 * view types (@verzo/ui integrations/fx-rates-types).
 */

type One<T> = { data: T }
type List<T> = { data: T[]; meta: { last_page: number; total: number } }
const ROOT = ["fx-rates"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

function useWorkspace() {
  return useSession((s) => s.workspaceId) ?? ""
}

/** The rate check screen (Office): tolerances, start a check for a date, poll it. */
export function useFxRatesScreen<
  T,
  I,
  S extends { group_run_id: string },
  D extends { status: string },
>() {
  const ws = useWorkspace()
  const client = useQueryClient()
  const runKey = useIdempotencyKey()
  const [selected, setSelected] = React.useState<string | null>(null)
  const tolerances = useQuery({
    queryKey: [...ROOT, ws, "tolerances"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<{ data: T[] }>(groupFxTolerancesGet(ws, undefined, signal)),
  })
  const runs = useQuery({
    queryKey: [...ROOT, ws, "runs"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<List<S>>(workflowsFxRatesRunsList(ws, undefined, undefined, signal)),
  })
  const current = selected ?? runs.data?.data[0]?.group_run_id ?? null
  const detail = useQuery({
    queryKey: [...ROOT, ws, "run", current],
    enabled: Boolean(ws && current),
    queryFn: ({ signal }) =>
      as<One<D>>(workflowsFxRatesRunsGet(ws, current!, undefined, signal)),
    refetchInterval: (q) =>
      q.state.data?.data.status === "running" ? 2000 : false,
  })
  const save = useMutation({
    mutationFn: (body: I) =>
      groupFxTolerancesUpdate(
        ws,
        body as Parameters<typeof groupFxTolerancesUpdate>[1]
      ),
    onSettled: () =>
      client.invalidateQueries({ queryKey: [...ROOT, ws, "tolerances"] }),
  })
  const start = useMutation({
    mutationFn: (rateDate: string) =>
      as<One<{ group_run_id: string }>>(
        workflowsFxRatesRunsCreate(ws, { rate_date: rateDate }, runKey.request)
      ),
    onSuccess: (r) => setSelected(r.data.group_run_id),
    onSettled: (_d, error) => {
      runKey.settle(error)
      return client.invalidateQueries({ queryKey: [...ROOT, ws, "runs"] })
    },
  })
  return {
    tolerances,
    saving: save.isPending,
    saveError: save.error,
    saved: save.isSuccess,
    save: (body: I) => save.mutate(body),
    runs,
    selected: current,
    select: setSelected,
    detail,
    starting: start.isPending,
    startError: start.error,
    start: (rateDate: string) => start.mutate(rateDate),
  }
}
