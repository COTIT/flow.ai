"use client"

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import { groupEntitiesList } from "./generated/group/group"
import {
  reviewCasesCallbacksCreate,
  reviewCasesDecide,
  reviewCasesList,
} from "./generated/review-cases/review-cases"
import { useIdempotencyKey } from "./idempotency"

/**
 * Vendor bank-detail change control (WF-18, contracts §16). Changes are found in SQL by the
 * daily job; bank numbers never reach this client (last 4 only). These only fetch and send.
 * Callers pass their narrower view types (@verzo/ui integrations/bank-changes-types).
 */

type One<T> = { data: T }
type List<T> = { data: T[]; meta: { last_page: number; total: number } }
const ROOT = ["bank-changes"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

function useWorkspace() {
  return useSession((s) => s.workspaceId) ?? ""
}

/** A call-back as the screen sends it. */
export type CallbackBody = {
  called_at: string
  contact_name: string
  outcome: string
  note?: string
}

/** The bank-changes screen (Office): cases, entity names, record a call-back, close a case. */
export function useBankChangesScreen<C, E>() {
  const ws = useWorkspace()
  const client = useQueryClient()
  const callKey = useIdempotencyKey()
  const closeKey = useIdempotencyKey()
  // shortcut: one page of 200, newest first; page it when cases grow.
  const cases = useQuery({
    queryKey: [...ROOT, ws, "cases"],
    enabled: Boolean(ws),
    // a 403 (no integration.reconcile) never heals by retrying
    retry: false,
    queryFn: ({ signal }) =>
      as<List<C>>(
        reviewCasesList(
          ws,
          { workflow_key: "wf18_bank_change", page_size: "200" },
          undefined,
          signal
        )
      ),
  })
  const entities = useQuery({
    queryKey: [...ROOT, ws, "entities"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<One<E[]>>(groupEntitiesList(ws, undefined, signal)),
  })
  const refresh = () => client.invalidateQueries({ queryKey: [...ROOT, ws] })
  const record = useMutation({
    mutationFn: (v: { id: string; body: CallbackBody }) =>
      reviewCasesCallbacksCreate(ws, v.id, v.body, callKey.request),
    onSettled: (_d, error) => {
      callKey.settle(error)
      return refresh()
    },
  })
  const close = useMutation({
    mutationFn: (v: { id: string; readRun: string; reason: string }) =>
      reviewCasesDecide(
        ws,
        v.id,
        { decision: "accept", reason: v.reason, snapshot_seen: v.readRun },
        closeKey.request
      ),
    onSettled: (_d, error) => {
      closeKey.settle(error)
      return refresh()
    },
  })
  return {
    cases,
    entities,
    recording: record.isPending ? (record.variables?.id ?? null) : null,
    recordError: record.error,
    recorded: record.isSuccess ? (record.variables?.id ?? null) : null,
    recordFor: record.variables?.id ?? null,
    record: (id: string, body: CallbackBody) => {
      close.reset()
      record.mutate({ id, body })
    },
    closing: close.isPending ? (close.variables?.id ?? null) : null,
    closeError: close.error,
    closeFor: close.variables?.id ?? null,
    close: (id: string, readRun: string, reason: string) => {
      record.reset()
      close.mutate({ id, readRun, reason })
    },
  }
}
