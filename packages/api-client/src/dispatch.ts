"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import { useApprovalRequest, useDecide } from "./business-approvals"
import {
  workflowsDispatchCheck,
  workflowsDispatchGet,
  workflowsDispatchList,
  workflowsDispatchSubmit,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * Order dispatch (WF-08, contracts §14): check an order, choose an option, follow the run.
 * Quantities and options come from the API (computed in SQL); these only fetch and send.
 * Callers pass their narrower view types (@verzo/ui integrations/dispatch-types).
 */

type One<T> = { data: T }
type List<T> = { data: T[]; meta: { last_page: number; total: number } }
const ROOT = ["dispatch"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

function useWorkspace() {
  return useSession((s) => s.workspaceId) ?? ""
}

/** One page of dispatch plans, status filter optional. */
export function useDispatchPlans<T>(params: {
  status?: string
  page?: string
}) {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "list", params],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<List<T>>(workflowsDispatchList(ws, params, undefined, signal)),
  })
}

/** One plan with lines and Odoo steps; polls while it is running. */
export function useDispatchPlan<T extends { status: string }>(
  id: string | null
) {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "one", id],
    enabled: Boolean(ws && id),
    queryFn: ({ signal }) =>
      as<One<T>>(workflowsDispatchGet(ws, id!, undefined, signal)),
    refetchInterval: (q) =>
      ["pending_approval", "executing"].includes(
        q.state.data?.data.status ?? ""
      )
        ? 3000
        : false,
  })
}

/** The dispatch screen (Office): check an order, pick a plan, submit an option. */
export function useDispatchScreen<
  S,
  D extends { status: string; approval_request_id: string | null },
>() {
  const ws = useWorkspace()
  const client = useQueryClient()
  const key = useIdempotencyKey()
  const [status, setStatus] = React.useState<string | null>(null)
  const [page, setPage] = React.useState(1)
  const [selected, setSelected] = React.useState<string | null>(null)
  const [submitted, setSubmitted] = React.useState<string | null>(null)
  const list = useDispatchPlans<S>({
    ...(status ? { status } : {}),
    page: String(page),
  })
  const detail = useDispatchPlan<D>(selected)
  const refresh = () => client.invalidateQueries({ queryKey: [...ROOT, ws] })
  const plan = detail.data?.data
  const request = useApprovalRequest<{
    fingerprint: string
    can_decide: boolean
  }>(plan?.status === "pending_approval" ? plan.approval_request_id : null)
  const decide = useDecide()
  const check = useMutation({
    mutationFn: (v: { pair: string; order: string }) =>
      as<One<D & { id: string }>>(
        workflowsDispatchCheck(ws, { pair_id: v.pair, order: v.order })
      ),
    onSuccess: (r) => {
      setSelected(r.data.id)
      setSubmitted(null)
    },
    onSettled: refresh,
  })
  const submit = useMutation({
    mutationFn: (v: { id: string; option: string }) =>
      workflowsDispatchSubmit(ws, v.id, { option: v.option }, key.request),
    onSuccess: (_r, v) => setSubmitted(v.option),
    onSettled: (_d, error) => {
      key.settle(error)
      return refresh()
    },
  })
  const select = (id: string | null) => {
    setSelected(id)
    setSubmitted(null)
    submit.reset()
  }
  return {
    status,
    setStatus: (s: string | null) => {
      setStatus(s)
      setPage(1)
      select(null)
    },
    page,
    setPage,
    list,
    selected,
    select,
    detail,
    checking: check.isPending,
    checkError: check.error,
    check: (pair: string, order: string) => {
      submit.reset()
      check.mutate({ pair, order })
    },
    busy: submit.isPending,
    error: submit.error,
    submitted,
    submit: (option: string) => {
      if (selected) submit.mutate({ id: selected, option })
    },
    /** Another person's approve or decline; the API refuses the requester (four eyes). */
    canDecide: Boolean(request.data?.data.can_decide),
    deciding: decide.isPending,
    decideError: decide.error,
    decide: (decision: "approve" | "reject") => {
      const r = request.data?.data
      if (plan?.approval_request_id && r)
        decide.mutate(
          {
            id: plan.approval_request_id,
            decision,
            fingerprint: r.fingerprint,
          },
          { onSettled: refresh }
        )
    },
  }
}
