"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import { integrationsPairsList } from "./generated/integrations/integrations"
import {
  workflowsIcBillsList,
  workflowsIcBillsScan,
  workflowsIcBillsSubmit,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * Intercompany bills (WF-13, contracts §16.11): proposals, scan now, submit for approval. Amounts
 * come from the API (SQL); these only fetch and send. Callers pass their view type
 * (@verzo/ui integrations/ic-bills-types). WF-16 orders reuse `useIcScreen` with their routes.
 */

type List<T> = { data: T[]; meta: { last_page: number; total: number } }
type Pair = { id: string; workflow_key: string; status: string }
type Confirm = { target_entity_id: string; amount: string }
const as = <T>(p: Promise<unknown>) => p as Promise<T>

/** One intercompany proposals workflow: its query root, pair key and generated calls. */
export type IcRoutes = {
  root: string
  workflowKey: string
  list(
    ws: string,
    params: { status?: string; page?: string },
    options: undefined,
    signal?: AbortSignal
  ): Promise<unknown>
  scan(ws: string, body: { pair_id: string }): Promise<unknown>
  submit(
    ws: string,
    id: string,
    body: Confirm,
    options: Parameters<typeof workflowsIcBillsSubmit>[3]
  ): Promise<unknown>
}

const BILLS: IcRoutes = {
  root: "ic-bills",
  workflowKey: "wf13_ic_bill",
  list: workflowsIcBillsList,
  scan: workflowsIcBillsScan,
  submit: workflowsIcBillsSubmit,
}

/** The intercompany bills screen (Office): filter, scan, submit. */
export function useIcBillsScreen<T>() {
  return useIcScreen<T>(BILLS)
}

/** An intercompany proposals screen (Office) on routes `r`: filter, scan, submit. */
export function useIcScreen<T>(r: IcRoutes) {
  const ws = useSession((s) => s.workspaceId) ?? ""
  const client = useQueryClient()
  const key = useIdempotencyKey()
  const [status, setStatus] = React.useState<string | null>(null)
  const [page, setPage] = React.useState(1)
  const [done, setDone] = React.useState<"submitted" | "scanQueued" | null>(
    null
  )
  const pairs = useQuery({
    queryKey: [r.root, ws, "pairs"],
    enabled: Boolean(ws),
    queryFn: async ({ signal }) => {
      const res = await as<List<Pair>>(
        integrationsPairsList(ws, undefined, undefined, signal)
      )
      const data = res.data
        .filter(
          (p) => p.workflow_key === r.workflowKey && p.status === "active"
        )
        .map((p, i) => ({ id: p.id, label: String(i + 1) }))
      return { data }
    },
  })
  const params = { ...(status ? { status } : {}), page: String(page) }
  const list = useQuery({
    queryKey: [r.root, ws, "list", params],
    enabled: Boolean(ws),
    queryFn: ({ signal }) => as<List<T>>(r.list(ws, params, undefined, signal)),
  })
  const refresh = () => client.invalidateQueries({ queryKey: [r.root, ws] })
  const scan = useMutation({
    mutationFn: (pair: string) => r.scan(ws, { pair_id: pair }),
    onSuccess: () => setDone("scanQueued"),
  })
  const submit = useMutation({
    mutationFn: (v: { id: string } & Confirm) =>
      r.submit(
        ws,
        v.id,
        { target_entity_id: v.target_entity_id, amount: v.amount },
        key.request
      ),
    onSuccess: () => setDone("submitted"),
    onSettled: (_d, error) => {
      key.settle(error)
      return refresh()
    },
  })
  const reset = () => {
    setDone(null)
    scan.reset()
    submit.reset()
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
    scanning: scan.isPending,
    submitting: submit.isPending ? (submit.variables?.id ?? null) : null,
    error: scan.error ?? submit.error,
    done,
    scan: (pair: string) => {
      reset()
      scan.mutate(pair)
    },
    submit: (v: { id: string } & Confirm) => {
      reset()
      submit.mutate(v)
    },
  }
}
