"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import {
  workflowsGroupArRunsCreate,
  workflowsGroupArRunsGet,
  workflowsGroupArStatementGet,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * Group receivables (WF-20, contracts §16): a check across every entity for customer payments that
 * probably belong to another entity's invoice, and one group statement per customer. Matches,
 * ageing buckets and totals come from the API (computed in SQL); these only fetch and send.
 * Callers pass their narrower view types (@verzo/ui integrations/group-receivables-types).
 */

type One<T> = { data: T }
const ROOT = ["group-receivables"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

/** The every-customer check: start a run, follow it until it finishes. */
export function useGroupArScreen<D extends { status: string }>() {
  const ws = useSession((s) => s.workspaceId) ?? ""
  const runKey = useIdempotencyKey()
  const [selected, setSelected] = React.useState<string | null>(null)
  const detail = useQuery({
    queryKey: [...ROOT, ws, "run", selected],
    enabled: Boolean(ws && selected),
    queryFn: ({ signal }) =>
      as<One<D>>(workflowsGroupArRunsGet(ws, selected!, undefined, signal)),
    refetchInterval: (q) =>
      q.state.data?.data.status === "running" ? 2000 : false,
  })
  const start = useMutation({
    mutationFn: () =>
      as<One<{ group_run_id: string }>>(
        workflowsGroupArRunsCreate(ws, {}, runKey.request)
      ),
    onSuccess: (r) => setSelected(r.data.group_run_id),
    onSettled: (_d, error) => runKey.settle(error),
  })
  return {
    detail,
    selected,
    starting: start.isPending,
    startError: start.error,
    start: () => start.mutate(),
  }
}

/** One group customer's statement (latest finished run) and a fresh read for it. */
export function useGroupStatementScreen<
  S extends { group_run_id: string | null },
  D extends { status: string },
>(partyId: string) {
  const ws = useSession((s) => s.workspaceId) ?? ""
  const client = useQueryClient()
  const runKey = useIdempotencyKey()
  const [selected, setSelected] = React.useState<string | null>(null)
  const statement = useQuery({
    queryKey: [...ROOT, ws, "statement", partyId],
    enabled: Boolean(ws && partyId),
    queryFn: ({ signal }) =>
      as<One<S>>(
        workflowsGroupArStatementGet(ws, partyId, undefined, undefined, signal)
      ),
    retry: false,
  })
  const detail = useQuery({
    queryKey: [...ROOT, ws, "run", selected],
    enabled: Boolean(ws && selected),
    queryFn: async ({ signal }) => {
      const r = await as<One<D>>(
        workflowsGroupArRunsGet(ws, selected!, undefined, signal)
      )
      if (r.data.status !== "running")
        await client.invalidateQueries({
          queryKey: [...ROOT, ws, "statement", partyId],
        })
      return r
    },
    refetchInterval: (q) =>
      q.state.data?.data.status === "running" ? 2000 : false,
  })
  const start = useMutation({
    mutationFn: () =>
      as<One<{ group_run_id: string }>>(
        workflowsGroupArRunsCreate(ws, { party_id: partyId }, runKey.request)
      ),
    onSuccess: (r) => setSelected(r.data.group_run_id),
    onSettled: (_d, error) => runKey.settle(error),
  })
  return {
    statement,
    detail,
    selected,
    starting: start.isPending,
    startError: start.error,
    start: () => start.mutate(),
  }
}
