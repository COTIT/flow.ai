"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import { integrationsPairsList } from "./generated/integrations/integrations"
import {
  workflowsReplenishmentAcknowledge,
  workflowsReplenishmentList,
  workflowsReplenishmentScan,
  workflowsReplenishmentSubmit,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * Low-stock replenishment (WF-06, contracts §11.10): proposals, scan now, submit, acknowledge.
 * Quantities and the estimate come from the API (SQL); these only fetch and send. Callers pass
 * their narrower view type (@verzo/ui integrations/replenishment-types).
 */

type List<T> = { data: T[]; meta: { last_page: number; total: number } }
type Pair = {
  id: string
  workflow_key: string
  status: string
  source_connection_id: string
}
const ROOT = ["replenishment"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

function useWorkspace() {
  return useSession((s) => s.workspaceId) ?? ""
}

/** WF-06 pairs as `{id, label, source}` options (`source`: the pair's source connection). */
export function useReplenishmentPairs() {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "pairs"],
    enabled: Boolean(ws),
    queryFn: async ({ signal }) => {
      const r = await as<List<Pair>>(
        integrationsPairsList(ws, undefined, undefined, signal)
      )
      const data = r.data
        .filter(
          (p) => p.workflow_key === "wf06_replenish" && p.status === "active"
        )
        .map((p, i) => ({
          id: p.id,
          label: String(i + 1),
          source: p.source_connection_id,
        }))
      return { data }
    },
  })
}

/** One page of proposals, status filter optional. */
export function useProposals<T>(params: { status?: string; page?: string }) {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "list", params],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<List<T>>(workflowsReplenishmentList(ws, params, undefined, signal)),
  })
}

/** The replenishment screen (Office): filter, scan, submit, acknowledge. */
export function useReplenishmentScreen<T>() {
  const ws = useWorkspace()
  const client = useQueryClient()
  const key = useIdempotencyKey()
  const [status, setStatus] = React.useState<string | null>(null)
  const [page, setPage] = React.useState(1)
  const [done, setDone] = React.useState<
    "submitted" | "acknowledged" | "scanQueued" | null
  >(null)
  const pairs = useReplenishmentPairs()
  const list = useProposals<T>({
    ...(status ? { status } : {}),
    page: String(page),
  })
  const refresh = () => client.invalidateQueries({ queryKey: [...ROOT, ws] })
  const scan = useMutation({
    mutationFn: (pair: string) =>
      workflowsReplenishmentScan(ws, { pair_id: pair }),
    onSuccess: () => setDone("scanQueued"),
  })
  const submit = useMutation({
    mutationFn: (id: string) =>
      workflowsReplenishmentSubmit(ws, id, key.request),
    onSuccess: () => setDone("submitted"),
    onSettled: (_d, error) => {
      key.settle(error)
      return refresh()
    },
  })
  const acknowledge = useMutation({
    mutationFn: (v: { id: string; reason: string }) =>
      workflowsReplenishmentAcknowledge(
        ws,
        v.id,
        { reason: v.reason },
        key.request
      ),
    onSuccess: () => setDone("acknowledged"),
    onSettled: (_d, error) => {
      key.settle(error)
      return refresh()
    },
  })
  const reset = () => {
    setDone(null)
    scan.reset()
    submit.reset()
    acknowledge.reset()
  }
  return {
    pairs,
    status,
    setStatus: (s: string | null) => {
      setStatus(s)
      setPage(1)
      reset()
    },
    page,
    setPage,
    list,
    busy: scan.isPending || submit.isPending || acknowledge.isPending,
    error: scan.error ?? submit.error ?? acknowledge.error,
    done,
    scan: (pair: string) => {
      reset()
      scan.mutate(pair)
    },
    submit: (id: string) => {
      reset()
      submit.mutate(id)
    },
    acknowledge: (id: string, reason: string) => {
      reset()
      acknowledge.mutate({ id, reason })
    },
  }
}
