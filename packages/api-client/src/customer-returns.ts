"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import { groupEntitiesList } from "./generated/group/group"
import {
  workflowsReturnsCreate,
  workflowsReturnsList,
  workflowsReturnsSubmit,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * Customer returns when sale and stock sit apart (WF-22, contracts §16.10-§16.11): group
 * entities, proposals, create (a Sayla draft built from the invoice), submit for approval. Rules,
 * quantities and amounts live in the API; these only fetch and send. Callers pass their narrower
 * view types (@verzo/ui integrations/customer-returns-types).
 */

type List<T> = { data: T[]; meta: { last_page: number; total: number } }
const ROOT = ["customer-returns"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

export type NewReturnInput = {
  sale_entity_id: string
  stock_entity_id: string
  invoice_ext_id: string
  lines: { invoice_line_ext_id: string; qty: string }[]
}

/** The customer returns screen (Office): entities, proposals, create, submit. */
export function useCustomerReturnsScreen<E, P>() {
  const ws = useSession((s) => s.workspaceId) ?? ""
  const client = useQueryClient()
  const createKey = useIdempotencyKey()
  const submitKey = useIdempotencyKey()
  const [page, setPage] = React.useState(1)
  const [done, setDone] = React.useState<"created" | "submitted" | null>(null)
  const entities = useQuery({
    queryKey: [...ROOT, ws, "entities"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<{ data: E[] }>(groupEntitiesList(ws, undefined, signal)),
  })
  const list = useQuery({
    queryKey: [...ROOT, ws, "list", page],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<List<P>>(
        workflowsReturnsList(ws, { page: String(page) }, undefined, signal)
      ),
  })
  const refresh = () => client.invalidateQueries({ queryKey: [...ROOT, ws] })
  const create = useMutation({
    mutationFn: (v: NewReturnInput) =>
      workflowsReturnsCreate(ws, v, createKey.request),
    onSuccess: () => setDone("created"),
    onSettled: (_d, error) => {
      createKey.settle(error)
      return refresh()
    },
  })
  const submit = useMutation({
    mutationFn: (v: { id: string; entities: string[] }) =>
      workflowsReturnsSubmit(
        ws,
        v.id,
        { target_entity_ids: v.entities },
        submitKey.request
      ),
    onSuccess: () => setDone("submitted"),
    onSettled: (_d, error) => {
      submitKey.settle(error)
      return refresh()
    },
  })
  const reset = () => {
    setDone(null)
    create.reset()
    submit.reset()
  }
  return {
    entities,
    list,
    page,
    setPage,
    creating: create.isPending,
    submitting: submit.isPending,
    error: create.error ?? submit.error,
    done,
    create: (v: NewReturnInput) => {
      reset()
      create.mutate(v)
    },
    submit: (id: string, entities: string[]) => {
      reset()
      submit.mutate({ id, entities })
    },
  }
}
