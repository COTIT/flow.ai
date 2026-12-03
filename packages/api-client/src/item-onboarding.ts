"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import { groupEntitiesList } from "./generated/group/group"
import {
  workflowsItemOnboardingCreate,
  workflowsItemOnboardingList,
  workflowsItemOnboardingSubmit,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * New item onboarding into every ERP (WF-15, contracts §16.10-§16.11): group entities, proposals,
 * create (a Sayla draft after a dry-run read), submit for approval. Rules live in the API; these
 * only fetch and send. Callers pass their narrower view types (@verzo/ui integrations/item-onboarding-types).
 */

type List<T> = { data: T[]; meta: { last_page: number; total: number } }
const ROOT = ["item-onboarding"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

export type NewItemInput = {
  label: string
  code: string
  uom?: string
  target_entity_ids: string[]
}

/** The item onboarding screen (Office): entities, proposals, create, submit. */
export function useItemOnboardingScreen<E, P>() {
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
        workflowsItemOnboardingList(
          ws,
          { page: String(page) },
          undefined,
          signal
        )
      ),
  })
  const refresh = () => client.invalidateQueries({ queryKey: [...ROOT, ws] })
  const create = useMutation({
    mutationFn: (v: NewItemInput) =>
      workflowsItemOnboardingCreate(
        ws,
        {
          label: v.label,
          fields: { code: v.code, ...(v.uom ? { uom: v.uom } : {}) },
          target_entity_ids: v.target_entity_ids,
        },
        createKey.request
      ),
    onSuccess: () => setDone("created"),
    onSettled: (_d, error) => {
      createKey.settle(error)
      return refresh()
    },
  })
  const submit = useMutation({
    mutationFn: (v: { id: string; entities: string[] }) =>
      workflowsItemOnboardingSubmit(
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
    create: (v: NewItemInput) => {
      reset()
      create.mutate(v)
    },
    submit: (id: string, entities: string[]) => {
      reset()
      submit.mutate({ id, entities })
    },
  }
}
