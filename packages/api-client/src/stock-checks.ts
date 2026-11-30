"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import {
  integrationsStockScopesGet,
  integrationsStockScopesUpdate,
} from "./generated/integrations/integrations"
import {
  reviewCasesDecide,
  reviewCasesList,
} from "./generated/review-cases/review-cases"
import {
  workflowsStockChecksCreate,
  workflowsStockChecksGet,
  workflowsStockChecksList,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * Cross-system stock checks (WF-04, contracts §11.8): location scopes, checks, review cases.
 * Results and quantities come from the API (compared in SQL); these only fetch and send.
 * Callers pass their narrower view types (@verzo/ui integrations/stock-types).
 */

type One<T> = { data: T }
type List<T> = { data: T[]; meta: { last_page: number; total: number } }
const ROOT = ["stock-checks"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

function useWorkspace() {
  return useSession((s) => s.workspaceId) ?? ""
}

/** A pair's location scopes. */
export function useStockScopes<T>(pair: string | null) {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "scopes", pair],
    enabled: Boolean(ws && pair),
    queryFn: ({ signal }) =>
      as<One<T[]>>(integrationsStockScopesGet(ws, pair!, undefined, signal)),
  })
}

/** The stock screen (Office): pair scopes, latest check, result filter, cases, run now. */
export function useStockScreen<Scope, Check, Case, ScopeInput>(
  pair: string | null
) {
  const ws = useWorkspace()
  const client = useQueryClient()
  const runKey = useIdempotencyKey()
  const decideKey = useIdempotencyKey()
  const [result, setResult] = React.useState<string | null>(null)
  const [done, setDone] = React.useState<null | "saved" | "queued" | "decided">(
    null
  )
  const scopes = useStockScopes<Scope>(pair)
  const checks = useQuery({
    queryKey: [...ROOT, ws, "checks", pair],
    enabled: Boolean(ws && pair),
    queryFn: ({ signal }) =>
      as<List<Check & { id: string; status: string }>>(
        workflowsStockChecksList(
          ws,
          { pair: pair!, page_size: "1" },
          undefined,
          signal
        )
      ),
    // a running check is polled until it ends
    refetchInterval: (q) =>
      q.state.data?.data[0]?.status === "running" ? 5000 : false,
  })
  const latestId = checks.data?.data[0]?.id ?? null
  const latestStatus = checks.data?.data[0]?.status
  const latest = useQuery({
    queryKey: [...ROOT, ws, "check", latestId, latestStatus, result],
    enabled: Boolean(ws && latestId),
    queryFn: ({ signal }) =>
      as<One<Check>>(
        workflowsStockChecksGet(
          ws,
          latestId!,
          result ? { result } : undefined,
          undefined,
          signal
        )
      ),
  })
  const cases = useQuery({
    queryKey: [...ROOT, ws, "cases"],
    enabled: Boolean(ws),
    // shortcut: one page of 200, filtered on screen; page it when cases grow
    queryFn: ({ signal }) =>
      as<List<Case>>(
        reviewCasesList(
          ws,
          { workflow_key: "wf04_stock", page_size: "200" },
          undefined,
          signal
        )
      ),
  })
  const invalidate = () => client.invalidateQueries({ queryKey: [...ROOT, ws] })
  const save = useMutation({
    mutationFn: (list: ScopeInput[]) =>
      integrationsStockScopesUpdate(ws, pair!, { scopes: list as never }),
    onSuccess: () => setDone("saved"),
    onSettled: invalidate,
  })
  const run = useMutation({
    mutationFn: () =>
      workflowsStockChecksCreate(ws, { pair_id: pair! }, runKey.request),
    onSuccess: () => setDone("queued"),
    onSettled: (_d, error) => {
      runKey.settle(error)
      return invalidate()
    },
  })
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
        decideKey.request
      ),
    onSuccess: () => setDone("decided"),
    onSettled: (_d, error) => {
      decideKey.settle(error)
      return invalidate()
    },
  })
  return {
    result,
    setResult,
    scopes,
    checks,
    latest,
    cases,
    done,
    busy: save.isPending || run.isPending || decide.isPending,
    error: save.error ?? run.error ?? decide.error,
    saveScopes: (list: ScopeInput[]) => {
      setDone(null)
      save.mutate(list)
    },
    runNow: () => {
      setDone(null)
      run.mutate()
    },
    decide: (id: string, readRun: string, decision: string, reason: string) => {
      setDone(null)
      decide.mutate({ id, readRun, decision, reason })
    },
  }
}
