"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import {
  groupCreditLimitsGet,
  groupCreditLimitsUpdate,
  groupPartiesSearch,
} from "./generated/group/group"
import {
  workflowsCreditExposureRunsCreate,
  workflowsCreditExposureRunsGet,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * Group credit limits and the credit exposure check (WF-17, contracts §16). Exposure and the
 * over / within answer come from the API (computed in SQL); these only fetch and send. Callers pass
 * their narrower view types (@verzo/ui integrations/credit-exposure-types).
 */

type One<T> = { data: T }
type List<T> = { data: T[]; meta: { last_page: number; total: number } }
const ROOT = ["credit-exposure"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

/** One group customer: its limits (full replace) and a credit exposure check across entities. */
export function useCreditExposureScreen<
  P extends { id: string },
  L extends {
    currency_ref: string
    limit_minor: number
    currency_decimals: number
  },
  D extends { status: string },
>(partyId: string) {
  const ws = useSession((s) => s.workspaceId) ?? ""
  const client = useQueryClient()
  const runKey = useIdempotencyKey()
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
  const limits = useQuery({
    queryKey: [...ROOT, ws, "limits", partyId],
    enabled: Boolean(ws && partyId),
    queryFn: ({ signal }) =>
      as<One<L[]>>(groupCreditLimitsGet(ws, partyId, undefined, signal)),
    retry: false,
  })
  const save = useMutation({
    mutationFn: (rows: L[]) =>
      groupCreditLimitsUpdate(ws, partyId, { limits: rows }),
    onSettled: () =>
      client.invalidateQueries({ queryKey: [...ROOT, ws, "limits", partyId] }),
  })
  const detail = useQuery({
    queryKey: [...ROOT, ws, "run", selected],
    enabled: Boolean(ws && selected),
    queryFn: ({ signal }) =>
      as<One<D>>(
        workflowsCreditExposureRunsGet(ws, selected!, undefined, signal)
      ),
    refetchInterval: (q) =>
      q.state.data?.data.status === "running" ? 2000 : false,
  })
  const start = useMutation({
    mutationFn: () =>
      as<One<{ group_run_id: string }>>(
        workflowsCreditExposureRunsCreate(
          ws,
          { party_id: partyId },
          runKey.request
        )
      ),
    onSuccess: (r) => setSelected(r.data.group_run_id),
    onSettled: (_d, error) => runKey.settle(error),
  })
  return {
    party,
    limits,
    saving: save.isPending,
    saved: save.isSuccess,
    saveError: save.error,
    save: (rows: L[]) => save.mutate(rows),
    detail,
    selected,
    starting: start.isPending,
    startError: start.error,
    start: () => start.mutate(),
  }
}
