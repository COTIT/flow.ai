"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import {
  groupPartiesScan,
  groupPartiesSearch,
  groupPartyLinksDecide,
} from "./generated/group/group"
import {
  workflowsCustomerViewRunsCreate,
  workflowsCustomerViewRunsGet,
  workflowsCustomerViewRunsList,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * Group customers (Y2) and the customer view across every ERP (WF-11, contracts §16). Totals and
 * suggestions come from the API (computed in SQL); these only fetch and send. Callers pass their
 * narrower view types (@verzo/ui integrations/customer-view-types).
 */

type One<T> = { data: T }
type List<T> = { data: T[]; meta: { last_page: number; total: number } }
const ROOT = ["customer-view"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

function useWorkspace() {
  return useSession((s) => s.workspaceId) ?? ""
}

/** Group customers matching `q` (label, record id), with a scan-now action. */
export function useGroupCustomersScreen<P>(q: string) {
  const ws = useWorkspace()
  const client = useQueryClient()
  const parties = useQuery({
    queryKey: [...ROOT, ws, "parties", q],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<List<P>>(
        groupPartiesSearch(
          ws,
          { kind: "customer", q: q || undefined, page_size: 50 },
          undefined,
          signal
        )
      ),
  })
  const scan = useMutation({
    mutationFn: () => groupPartiesScan(ws, { kind: "customer" }),
    onSettled: () =>
      client.invalidateQueries({ queryKey: [...ROOT, ws, "parties"] }),
  })
  return {
    parties,
    scanning: scan.isPending,
    scanned: scan.isSuccess,
    scanError: scan.error,
    scan: () => scan.mutate(),
  }
}

/** One group customer: its links (confirm / reject) and its view across entities. */
export function useCustomerViewScreen<
  P extends { id: string },
  S extends { group_run_id: string; party_id: string },
  D extends { status: string },
>(partyId: string) {
  const ws = useWorkspace()
  const client = useQueryClient()
  const runKey = useIdempotencyKey()
  const decideKey = useIdempotencyKey()
  const [selected, setSelected] = React.useState<string | null>(null)
  const party = useQuery({
    queryKey: [...ROOT, ws, "party", partyId],
    enabled: Boolean(ws && partyId),
    queryFn: async ({ signal }) => {
      const r = await as<List<P>>(
        groupPartiesSearch(ws, { q: partyId }, undefined, signal)
      )
      const found = r.data.find((p) => p.id === partyId)
      if (!found) throw { response: { status: 404 } }
      return { data: found }
    },
    retry: false,
  })
  const runs = useQuery({
    queryKey: [...ROOT, ws, "runs"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<List<S>>(
        workflowsCustomerViewRunsList(ws, undefined, undefined, signal)
      ),
  })
  const mine = (runs.data?.data ?? []).filter((r) => r.party_id === partyId)
  const current = selected ?? mine[0]?.group_run_id ?? null
  const detail = useQuery({
    queryKey: [...ROOT, ws, "run", current],
    enabled: Boolean(ws && current),
    queryFn: ({ signal }) =>
      as<One<D>>(workflowsCustomerViewRunsGet(ws, current!, undefined, signal)),
    refetchInterval: (q) =>
      q.state.data?.data.status === "running" ? 2000 : false,
  })
  const start = useMutation({
    mutationFn: (v: { from: string; to: string }) =>
      as<One<{ group_run_id: string }>>(
        workflowsCustomerViewRunsCreate(
          ws,
          { party_id: partyId, date_from: v.from, date_to: v.to },
          runKey.request
        )
      ),
    onSuccess: (r) => setSelected(r.data.group_run_id),
    onSettled: (_d, error) => {
      runKey.settle(error)
      return client.invalidateQueries({ queryKey: [...ROOT, ws, "runs"] })
    },
  })
  const decide = useMutation({
    mutationFn: (v: {
      link: string
      ext_id: string
      decision: "confirm" | "reject"
      reason?: string
    }) =>
      groupPartyLinksDecide(
        ws,
        partyId,
        v.link,
        { decision: v.decision, ext_id: v.ext_id, reason: v.reason },
        decideKey.request
      ),
    onSettled: (_d, error) => {
      decideKey.settle(error)
      return client.invalidateQueries({ queryKey: [...ROOT, ws] })
    },
  })
  return {
    party,
    runs: {
      ...runs,
      data: runs.data ? { ...runs.data, data: mine } : undefined,
    },
    selected: current,
    select: setSelected,
    detail,
    starting: start.isPending,
    startError: start.error,
    start: (from: string, to: string) => start.mutate({ from, to }),
    deciding: decide.isPending,
    decideError: decide.error,
    decide: (
      link: string,
      ext_id: string,
      decision: "confirm" | "reject",
      reason?: string
    ) => decide.mutate({ link, ext_id, decision, reason }),
  }
}
