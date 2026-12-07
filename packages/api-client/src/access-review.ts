"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import {
  groupAccessRightsGet,
  groupAccessRightsUpdate,
  groupEntitiesList,
  groupPartiesSearch,
  groupPartyLinksDecide,
} from "./generated/group/group"
import {
  workflowsAccessReviewRunsCreate,
  workflowsAccessReviewRunsGet,
  workflowsAccessReviewRunsList,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * Access review across ERPs (WF-19, contracts §16). Person suggestions and conflicts come from
 * the API (computed in SQL); these only fetch and send. Callers pass their narrower view types
 * (@verzo/ui integrations/access-review-types).
 */

type One<T> = { data: T }
type List<T> = { data: T[]; meta: { last_page: number; total: number } }
const ROOT = ["access-review"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

function useWorkspace() {
  return useSession((s) => s.workspaceId) ?? ""
}

/** The access review screen (Office): rights, start a review, poll it, confirm people. */
export function useAccessReviewScreen<
  R,
  I,
  E extends { id: string },
  P extends { id: string },
  S extends { group_run_id: string },
  D extends { status: string },
>() {
  const ws = useWorkspace()
  const client = useQueryClient()
  const runKey = useIdempotencyKey()
  const decideKey = useIdempotencyKey()
  const [selected, setSelected] = React.useState<string | null>(null)
  const rights = useQuery({
    queryKey: [...ROOT, ws, "rights"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<One<R>>(groupAccessRightsGet(ws, undefined, signal)),
  })
  const entities = useQuery({
    queryKey: [...ROOT, ws, "entities"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<{ data: E[] }>(groupEntitiesList(ws, undefined, signal)),
  })
  const runs = useQuery({
    queryKey: [...ROOT, ws, "runs"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<List<S>>(
        workflowsAccessReviewRunsList(ws, undefined, undefined, signal)
      ),
  })
  const current = selected ?? runs.data?.data[0]?.group_run_id ?? null
  const detail = useQuery({
    queryKey: [...ROOT, ws, "run", current],
    enabled: Boolean(ws && current),
    queryFn: ({ signal }) =>
      as<One<D>>(workflowsAccessReviewRunsGet(ws, current!, undefined, signal)),
    refetchInterval: (q) =>
      q.state.data?.data.status === "running" ? 2000 : false,
  })
  const status = detail.data?.data.status
  // keyed on run + status: a run that finishes before the first poll never shows "running",
  // so a running flag alone left the pre-run (empty) list on screen
  const people = useQuery({
    queryKey: [...ROOT, ws, "people", current, status],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<List<P>>(
        groupPartiesSearch(
          ws,
          { kind: "person", status: "suggested", page_size: 50 },
          undefined,
          signal
        )
      ),
  })
  const save = useMutation({
    mutationFn: (body: I) =>
      groupAccessRightsUpdate(
        ws,
        body as Parameters<typeof groupAccessRightsUpdate>[1]
      ),
    onSettled: () => client.invalidateQueries({ queryKey: [...ROOT, ws] }),
  })
  const start = useMutation({
    mutationFn: () =>
      as<One<{ group_run_id: string }>>(
        workflowsAccessReviewRunsCreate(ws, {}, runKey.request)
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
    rights,
    entities,
    saving: save.isPending,
    saveError: save.error,
    saved: save.isSuccess,
    save: (body: I) => save.mutate(body),
    runs,
    selected: current,
    select: setSelected,
    detail,
    people,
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
