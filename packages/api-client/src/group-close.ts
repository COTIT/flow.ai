"use client"

import * as React from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useSession } from "./auth"
import {
  groupAccountMapGet,
  groupAccountMapUpdate,
  groupAccountsGet,
  groupAccountsUpdate,
} from "./generated/group/group"
import {
  workflowsClosePacksCreate,
  workflowsClosePacksCsv,
  workflowsClosePacksGet,
} from "./generated/workflows/workflows"
import { useIdempotencyKey } from "./idempotency"
import { useGroupEntities } from "./intercompany"

/**
 * Group close pack (WF-12, contracts §16) and the Y5 group chart. Sums, checks and totals come
 * from the API (computed in SQL); these only fetch and send. Callers pass their narrower view
 * types (@verzo/ui group/close-pack-types).
 */

type One<T> = { data: T }
const ROOT = ["group-close"] as const
const as = <T>(p: Promise<unknown>) => p as Promise<T>

type ChartRow = { code: string; name: string; class: string }
type MapRow = { account_ext_id: string; group_account_id: string }

/** The group close screen (Office): prepare a pack, poll it while reading, map, download. */
export function useGroupCloseScreen<
  E,
  A,
  P extends { run_status: string; period_end: string },
>(pack: string | null, open: (id: string) => void) {
  const ws = useSession((s) => s.workspaceId) ?? ""
  const client = useQueryClient()
  const key = useIdempotencyKey()
  const entities = useGroupEntities<E>()
  const accounts = useQuery({
    queryKey: [...ROOT, ws, "accounts"],
    enabled: Boolean(ws),
    queryFn: ({ signal }) =>
      as<One<A[]>>(groupAccountsGet(ws, undefined, signal)),
  })
  const detail = useQuery({
    queryKey: [...ROOT, ws, "pack", pack],
    enabled: Boolean(ws && pack),
    queryFn: ({ signal }) =>
      as<One<P>>(workflowsClosePacksGet(ws, pack!, undefined, signal)),
    refetchInterval: (q) =>
      q.state.data?.data.run_status === "running" ? 2000 : false,
  })
  const prepare = useMutation({
    mutationFn: (end: string) =>
      as<One<{ close_pack_id: string }>>(
        workflowsClosePacksCreate(ws, { period_end: end }, key.request)
      ),
    onSuccess: (r) => open(r.data.close_pack_id),
    onSettled: (_d, error) => key.settle(error),
  })
  const chart = useMutation({
    mutationFn: (rows: ChartRow[]) =>
      groupAccountsUpdate(ws, {
        accounts: rows as Parameters<typeof groupAccountsUpdate>[1]["accounts"],
      }),
    onSettled: () =>
      client.invalidateQueries({ queryKey: [...ROOT, ws, "accounts"] }),
  })
  const [mapSaved, setMapSaved] = React.useState<string | null>(null)
  const map = useMutation({
    // Full replace on the server: today's map plus the new rows (a new row wins).
    mutationFn: async (v: { entity: string; rows: MapRow[] }) => {
      const cur = (await groupAccountMapGet(ws, v.entity)) as One<MapRow[]>
      const keep = cur.data.filter(
        (m) => !v.rows.some((r) => r.account_ext_id === m.account_ext_id)
      )
      await groupAccountMapUpdate(ws, v.entity, { maps: [...keep, ...v.rows] })
      return v.entity
    },
    onMutate: () => setMapSaved(null),
    onSuccess: (entity) => setMapSaved(entity),
  })
  return {
    entities,
    accounts,
    pack: pack ? detail : null,
    preparing: prepare.isPending,
    prepareError: prepare.error,
    prepare: (end: string) => prepare.mutate(end),
    savingChart: chart.isPending,
    chartError: chart.error,
    chartSaved: chart.isSuccess,
    saveChart: (rows: ChartRow[]) => chart.mutate(rows),
    savingMap: map.isPending ? (map.variables?.entity ?? null) : null,
    mapError: map.error,
    mapSaved,
    saveMap: (entity: string, rows: MapRow[]) => map.mutate({ entity, rows }),
    /** The pack's CSV (the screen's group totals) saved as a file. */
    download: () => {
      const p = detail.data?.data
      if (!pack || !p) return
      void workflowsClosePacksCsv(ws, pack).then((text) => {
        const url = URL.createObjectURL(
          new Blob([text as string], { type: "text/csv" })
        )
        const a = document.createElement("a")
        a.href = url
        a.download = `group-close-pack-${p.period_end}.csv`
        a.click()
        URL.revokeObjectURL(url)
      })
    },
  }
}
