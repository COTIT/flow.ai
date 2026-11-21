"use client"

import { useMutation, useQuery } from "@tanstack/react-query"

import { useSession } from "./auth"
import {
  reportsCrossDefinitionsCreate,
  reportsCrossDefinitionsList,
  reportsCrossRunsCreate,
  reportsCrossRunsGet,
  reportsCrossTemplatesList,
} from "./generated/reports-cross/reports-cross"
import { useIdempotencyKey } from "./idempotency"

/**
 * Cross-ERP reports (WF-05, contracts §11.9): templates, runs and saved definitions. Totals,
 * counts and match states come from the API (summed in SQL); these only fetch and send.
 * Callers pass their narrower view types (@verzo/ui integrations/cross-report types).
 */

type One<T> = { data: T }
const ROOT = ["cross-reports"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

function useWorkspace() {
  return useSession((s) => s.workspaceId) ?? ""
}

/** The report templates. */
export function useCrossTemplates<T>() {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "templates"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<One<T[]>>(reportsCrossTemplatesList(ws, undefined, signal)),
  })
}

/** Start a run; answers `{data:{report_run_id}}`. */
export function useCreateCrossRun() {
  const ws = useWorkspace()
  const key = useIdempotencyKey()
  return useMutation({
    mutationFn: (v: {
      template_key: string
      pair_id: string
      date_from: string
      date_to: string
    }) =>
      as<One<{ report_run_id: string }>>(
        reportsCrossRunsCreate(ws, v, key.request)
      ),
    onSettled: (_d, error) => key.settle(error),
  })
}

/** One run; polls every 2 s while it is queued or running. */
export function useCrossRun<T extends { status: string }>(
  id: string | null | undefined,
  params: { match_state?: string; page?: number; page_size?: number } = {}
) {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "run", id, params],
    enabled: Boolean(ws && id),
    queryFn: ({ signal }) =>
      as<One<T>>(reportsCrossRunsGet(ws, id!, params, undefined, signal)),
    refetchInterval: (q) => {
      const s = q.state.data?.data.status
      return s === "queued" || s === "running" ? 2000 : false
    },
  })
}

/** Saved and one-off definitions, newest first. */
export function useCrossDefinitions<T>() {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "definitions"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<One<T[]>>(reportsCrossDefinitionsList(ws, undefined, signal)),
  })
}

/** Save a definition (feeds the `cross_erp_exceptions` email when `saved`). */
export function useCreateCrossDefinition() {
  const ws = useWorkspace()
  return useMutation({
    mutationFn: (v: {
      template_key: string
      pair_id: string
      params: { date_from: string; date_to: string }
      saved: boolean
    }) =>
      as<One<{ report_definition_id: string }>>(
        reportsCrossDefinitionsCreate(ws, v)
      ),
  })
}
