"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import {
  groupPartiesSearch,
  groupPartyLinksDecide,
} from "./generated/group/group"
import {
  workflowsVendorDedupeRunsCreate,
  workflowsVendorDedupeRunsGet,
  workflowsVendorDedupeRunsList,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * Group vendors and the duplicate bill check (WF-14, contracts §16). Suggestions and duplicates
 * come from the API (computed in SQL); these only fetch and send. Callers pass their narrower
 * view types (@verzo/ui integrations/vendor-dedupe-types).
 */

type One<T> = { data: T }
type List<T> = { data: T[]; meta: { last_page: number; total: number } }
const ROOT = ["vendor-dedupe"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

function useWorkspace() {
  return useSession((s) => s.workspaceId) ?? ""
}

/** The group vendors screen (Office): start a check, poll it, confirm suggested vendor links. */
export function useVendorDedupeScreen<
  P extends { id: string },
  S extends { group_run_id: string },
  D extends { status: string },
>() {
  const ws = useWorkspace()
  const client = useQueryClient()
  const runKey = useIdempotencyKey()
  const decideKey = useIdempotencyKey()
  const [selected, setSelected] = React.useState<string | null>(null)
  const runs = useQuery({
    queryKey: [...ROOT, ws, "runs"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<List<S>>(
        workflowsVendorDedupeRunsList(ws, undefined, undefined, signal)
      ),
  })
  const current = selected ?? runs.data?.data[0]?.group_run_id ?? null
  const detail = useQuery({
    queryKey: [...ROOT, ws, "run", current],
    enabled: Boolean(ws && current),
    queryFn: ({ signal }) =>
      as<One<D>>(workflowsVendorDedupeRunsGet(ws, current!, undefined, signal)),
    refetchInterval: (q) =>
      q.state.data?.data.status === "running" ? 2000 : false,
  })
  const status = detail.data?.data.status
  // keyed on run + status: a run that finishes before the first poll never shows "running",
  // so a running flag alone left the pre-run (empty) list on screen
  const vendors = useQuery({
    queryKey: [...ROOT, ws, "vendors", current, status],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<List<P>>(
        groupPartiesSearch(
          ws,
          { kind: "vendor", status: "suggested", page_size: 50 },
          undefined,
          signal
        )
      ),
  })
  const start = useMutation({
    mutationFn: () =>
      as<One<{ group_run_id: string }>>(
        workflowsVendorDedupeRunsCreate(ws, {}, runKey.request)
      ),
    onSuccess: (r) => setSelected(r.data.group_run_id),
    onSettled: (_d, error) => {
      runKey.settle(error)
      return client.invalidateQueries({ queryKey: [...ROOT, ws, "runs"] })
    },
  })
  const decide = useMutation({
    mutationFn: (v: {
      party: string
      link: string
      ext_id: string
      decision: "confirm" | "reject"
      reason?: string
    }) =>
      groupPartyLinksDecide(
        ws,
        v.party,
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
    runs,
    selected: current,
    select: setSelected,
    detail,
    vendors,
    starting: start.isPending,
    startError: start.error,
    start: () => start.mutate(),
    deciding: decide.isPending,
    decideError: decide.error,
    decide: (
      party: string,
      link: string,
      extId: string,
      decision: "confirm" | "reject",
      reason?: string
    ) => decide.mutate({ party, link, ext_id: extId, decision, reason }),
  }
}
