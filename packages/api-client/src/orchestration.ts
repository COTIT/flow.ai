"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import {
  workflowsDefinitionsGet,
  workflowsDefinitionsList,
  workflowsDefinitionsPublish,
  workflowsDefinitionsRetire,
  workflowsDefinitionsTest,
  workflowsRunsCancel,
  workflowsRunsGet,
  workflowsRunsList,
  workflowsRunsResume,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"

/**
 * Order-to-fulfilment workflows (WF-07, contracts §11.11): definitions with versions, dry run,
 * publish, retire, runs with their steps, resume and cancel. The API validates and decides
 * everything; these only fetch and send. Callers pass their view types (@verzo/ui workflows-types).
 */

type One<T> = { data: T }
type List<T> = { data: T[]; meta: { last_page: number; total: number } }
const ROOT = ["workflows07"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

function useWorkspace() {
  return useSession((s) => s.workspaceId) ?? ""
}

/** One page of workflows. */
export function useWorkflowDefinitions<T>(page: number) {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "definitions", page],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<List<T>>(
        workflowsDefinitionsList(ws, { page: String(page) }, undefined, signal)
      ),
  })
}

/** One workflow with its versions. */
export function useWorkflowDefinition<T>(id: string | null) {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "definition", id],
    enabled: Boolean(ws && id),
    queryFn: ({ signal }) =>
      as<One<T>>(workflowsDefinitionsGet(ws, id!, undefined, signal)),
  })
}

/** Runs, filtered by workflow and/or comma-separated statuses. */
export function useWorkflowRuns<T>(
  params: {
    definition?: string
    status?: string
    page?: string
  },
  enabled = true
) {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "runs", params],
    enabled: Boolean(ws) && enabled,
    queryFn: ({ signal }) =>
      as<List<T>>(workflowsRunsList(ws, params, undefined, signal)),
  })
}

/** One run with its steps. */
export function useWorkflowRun<T>(id: string | null) {
  const ws = useWorkspace()
  return useQuery({
    queryKey: [...ROOT, ws, "run", id],
    enabled: Boolean(ws && id),
    queryFn: ({ signal }) =>
      as<One<T>>(workflowsRunsGet(ws, id!, undefined, signal)),
  })
}

/** Resume (hand-off or wait done) and cancel, each with a reason and an Idempotency-Key. */
export function useRunMove<T>() {
  const ws = useWorkspace()
  const client = useQueryClient()
  const key = useIdempotencyKey()
  return useMutation({
    mutationFn: (v: {
      run: string
      move: "resume" | "cancel"
      reason: string
    }) =>
      as<One<T>>(
        (v.move === "resume" ? workflowsRunsResume : workflowsRunsCancel)(
          ws,
          v.run,
          { reason: v.reason },
          key.request
        )
      ),
    onSettled: (_d, error) => {
      key.settle(error)
      return client.invalidateQueries({ queryKey: [...ROOT, ws] })
    },
  })
}

/** The Office workflows screen: selected workflow, dry run, publish, retire, selected run. */
export function useWorkflowsScreen<L, D, T, R>() {
  const ws = useWorkspace()
  const client = useQueryClient()
  const key = useIdempotencyKey()
  const [page, setPage] = React.useState(1)
  const [selected, setSelected] = React.useState<string | null>(null)
  const [run, setRun] = React.useState<string | null>(null)
  const list = useWorkflowDefinitions<L>(page)
  const detail = useWorkflowDefinition<D>(selected)
  const runs = useWorkflowRuns<R>(
    selected ? { definition: selected } : {},
    Boolean(selected)
  )
  const runDetail = useWorkflowRun<R>(run)
  const refresh = () => client.invalidateQueries({ queryKey: [...ROOT, ws] })
  const test = useMutation({
    mutationFn: (version: number) =>
      as<One<T>>(workflowsDefinitionsTest(ws, selected!, version)),
  })
  const publish = useMutation({
    mutationFn: (version: number) =>
      workflowsDefinitionsPublish(ws, selected!, version, key.request),
    onSettled: (_d, error) => {
      key.settle(error)
      return refresh()
    },
  })
  const retire = useMutation({
    mutationFn: () => workflowsDefinitionsRetire(ws, selected!),
    onSettled: refresh,
  })
  const move = useRunMove<R>()
  const reset = () => {
    test.reset()
    publish.reset()
    retire.reset()
    move.reset()
  }
  return {
    page,
    setPage,
    list,
    selected,
    select: (id: string | null) => {
      setSelected(id)
      setRun(null)
      reset()
    },
    detail,
    runs,
    run,
    selectRun: (id: string | null) => {
      setRun(id)
      move.reset()
    },
    runDetail,
    test: (version: number) => test.mutate(version),
    testResult: test.data?.data ?? null,
    testing: test.isPending,
    publish: (version: number) => publish.mutate(version),
    published: publish.isSuccess,
    retire: () => retire.mutate(),
    retired: retire.isSuccess,
    move: (move_: "resume" | "cancel", reason: string) => {
      if (run) move.mutate({ run, move: move_, reason })
    },
    moved: move.isSuccess ? (move.variables?.move ?? null) : null,
    busy: publish.isPending || retire.isPending || move.isPending,
    error: test.error ?? publish.error ?? retire.error ?? move.error,
  }
}
