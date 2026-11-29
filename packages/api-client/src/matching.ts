"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import {
  integrationsTolerancesGet,
  integrationsTolerancesUpdate,
} from "./generated/integrations/integrations"
import {
  reviewCasesDecide,
  reviewCasesList,
} from "./generated/review-cases/review-cases"
import {
  workflowsMatchesGet,
  workflowsMatchesList,
  workflowsMatchesRerun,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * PO, receipt and bill matching (WF-02, contracts §11.6): matches, review cases, tolerances.
 * Results and quantities come from the API (compared in SQL); these only fetch and send.
 * Callers pass their narrower view types (@verzo/ui integrations/matching-types).
 */

type One<T> = { data: T }
type List<T> = { data: T[]; meta: { last_page: number; total: number } }
const ROOT = ["matching"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

function useWorkspace() {
  return useSession((s) => s.workspaceId) ?? ""
}

/** One page of PO matches, worst result filter optional. */
export function useMatches<T>(params: { result?: string; page?: string }) {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "list", params],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<List<T>>(workflowsMatchesList(ws, params, undefined, signal)),
  })
}

/** One PO's latest run with its lines. */
export function useMatch<T>(poRef: string | null) {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "one", poRef],
    enabled: Boolean(ws && poRef),
    queryFn: ({ signal }) =>
      as<One<T>>(
        workflowsMatchesGet(ws, encodeURIComponent(poRef!), undefined, signal)
      ),
  })
}

/** WF-02 review cases. shortcut: one page of 200, filtered on screen; page it when cases grow. */
export function useReviewCases<T>() {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "cases"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<List<T>>(
        reviewCasesList(
          ws,
          { workflow_key: "wf02_match", page_size: "200" },
          undefined,
          signal
        )
      ),
  })
}

/** A pair's tolerances. */
export function useTolerances<T>(pair: string | null) {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "tolerances", pair],
    enabled: Boolean(ws && pair),
    queryFn: ({ signal }) =>
      as<One<T[]>>(integrationsTolerancesGet(ws, pair!, undefined, signal)),
  })
}

/** Replace a pair's tolerances. */
export function useSaveTolerances<T>(pair: string) {
  const ws = useWorkspace()
  const client = useQueryClient()
  return useMutation({
    mutationFn: (tolerances: T[]) =>
      integrationsTolerancesUpdate(ws, pair, {
        tolerances: tolerances as never,
      }),
    onSettled: () =>
      client.invalidateQueries({ queryKey: [...ROOT, ws, "tolerances", pair] }),
  })
}

/** The matching screen (Office): result filter, selected PO, decide and rerun. */
export function useMatchingScreen<S, D, C>() {
  const ws = useWorkspace()
  const client = useQueryClient()
  const key = useIdempotencyKey()
  const [result, setResult] = React.useState<string | null>(null)
  const [page, setPage] = React.useState(1)
  const [selected, setSelected] = React.useState<string | null>(null)
  const [done, setDone] = React.useState(false)
  const [rerunDone, setRerunDone] = React.useState(false)
  const list = useMatches<S>({
    ...(result ? { result } : {}),
    page: String(page),
  })
  const detail = useMatch<D>(selected)
  const cases = useReviewCases<C>()
  const decide = useMutation({
    mutationFn: (v: {
      id: string
      readRun: string
      decision: string
      reason: string
    }) =>
      reviewCasesDecide(
        ws,
        v.id,
        { decision: v.decision, reason: v.reason, snapshot_seen: v.readRun },
        key.request
      ),
    onSuccess: () => setDone(true),
    onSettled: (_d, error) => {
      key.settle(error)
      return client.invalidateQueries({ queryKey: [...ROOT, ws] })
    },
  })
  const rerun = useMutation({
    mutationFn: (poRef: string) =>
      workflowsMatchesRerun(ws, encodeURIComponent(poRef)),
    onSuccess: () => setRerunDone(true),
  })
  const select = (poRef: string | null) => {
    setSelected(poRef)
    setDone(false)
    setRerunDone(false)
    decide.reset()
  }
  return {
    result,
    setResult: (r: string | null) => {
      setResult(r)
      setPage(1)
      select(null)
    },
    page,
    setPage,
    list,
    selected,
    select,
    detail,
    cases,
    busy: decide.isPending,
    error: decide.error ?? rerun.error,
    done,
    decide: (id: string, readRun: string, decision: string, reason: string) => {
      setDone(false)
      decide.mutate({ id, readRun, decision, reason })
    },
    rerun: () => {
      if (selected) rerun.mutate(selected)
    },
    rerunDone,
  }
}
