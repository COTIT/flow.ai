import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  farmSupplyCreate,
  farmSupplyDispatchOptions,
  farmSupplyOptions,
  farmSupplyRawProduct,
} from '@sayla/api-client/endpoints/farm-supply'
import { warehousesCreate, warehousesUpdate, warehousesSetDefault } from '@sayla/api-client/endpoints/warehouses'
import { lotsStock } from '@sayla/api-client/endpoints/lots'
import { supplyChainDispatch, supplyChainList } from '@sayla/api-client/endpoints/supply-chain'
import { supplyLinksGrant, supplyLinksList, supplyLinksPartner, supplyLinksRevoke } from '@sayla/api-client/endpoints/supply-links'
import type { CreateBatchRequest, LinkResource, SupplyTransferResource } from '@sayla/api-client/model'

import { workspaceId } from '@/app/workspace'

/**
 * The farm side of supply: links this workspace grants, and lot stock it sends over a live one.
 * Every rule (who may grant, which fields, live link, enough free stock) is the API's; its refusal
 * is what the screen shows. The shop side (accept, receive, packing) is the office app's.
 *
 * Grant and dispatch carry the form's `Idempotency-Key`: a retry after a lost reply replays the
 * first answer instead of granting or sending twice.
 */

export type SupplyLink = LinkResource
export type SupplyTransfer = SupplyTransferResource

/** The API's largest page; lists are read to their last page. */
const PAGE_SIZE = 100

const KEYS = {
  links: ['supplyLinks'],
  transfers: ['supplyTransfers'],
  dispatchOptions: ['supplyDispatchOptions'],
  lotStock: (lotId: string) => ['supplyLotStock', lotId],
  batchOptions: (villageId: string, cropId: string) => ['supplyBatchOptions', villageId, cropId],
} as const

/** One key per form attempt, made by the screen; sent as the `Idempotency-Key` header. */
const idempotent = (key: string) => ({ headers: { 'Idempotency-Key': key } })

async function readAll<T>(
  read: (params: { page: number; page_size: number }) => Promise<{ data: T[]; meta: { last_page: number } }>,
): Promise<T[]> {
  const rows: T[] = []
  for (let page = 1, last = 1; page <= last; page++) {
    const reply = await read({ page, page_size: PAGE_SIZE })
    rows.push(...reply.data)
    last = reply.meta.last_page
  }
  return rows
}

export function useSupplyLinks() {
  return useQuery({
    queryKey: KEYS.links,
    queryFn: async () =>
      (await readAll((p) => supplyLinksList(workspaceId(), p))).filter((l) => l.direction === 'outgoing'),
  })
}

export function useGrantLink() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: async ({ toWorkspaceId, fields, idempotencyKey }: { toWorkspaceId: string; fields: string[]; idempotencyKey: string }) =>
      (await supplyLinksGrant(workspaceId(), { to_workspace_id: toWorkspaceId, fields }, idempotent(idempotencyKey))).data,
    onSuccess: () => client.invalidateQueries({ queryKey: KEYS.links }),
  })
}

/** The shop a grant would go to, named by its id: one id at a time, the API lists no workspaces. */
export function useLinkPartner(toWorkspaceId: string) {
  return useQuery({
    queryKey: ['supplyLinkPartner', toWorkspaceId],
    enabled: toWorkspaceId !== '',
    // A 422 is the answer (no such shop), not a hiccup.
    retry: false,
    queryFn: async () => (await supplyLinksPartner(workspaceId(), { to_workspace_id: toWorkspaceId })).data,
  })
}

export function useRevokeLink() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: (linkId: string) => supplyLinksRevoke(workspaceId(), linkId),
    onSuccess: () => client.invalidateQueries({ queryKey: KEYS.links }),
  })
}

export function useSupplyTransfers() {
  return useQuery({
    queryKey: KEYS.transfers,
    queryFn: async () =>
      (await readAll((p) => supplyChainList(workspaceId(), p))).filter((t) => t.direction === 'outgoing'),
  })
}

/**
 * What a dispatch may send, from one farm-guarded read (ops and admin hold no office rights):
 * the live links this workspace granted, the raw lots of supply batches (the API refuses any
 * other), receiving warehouses and those holding free stock.
 */
export function useDispatchOptions() {
  return useQuery({
    queryKey: KEYS.dispatchOptions,
    queryFn: async () => (await farmSupplyDispatchOptions(workspaceId())).data,
  })
}

type WarehouseChange =
  | { action: 'create'; name: string }
  | { action: 'rename'; id: string; name: string }
  | { action: 'default'; id: string }

/** Each action is checked by its own workspace permission. */
export function useSaveWarehouse() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: async (input: WarehouseChange) => {
      const workspace = workspaceId()
      if (input.action === 'create') await warehousesCreate(workspace, { name: input.name })
      else if (input.action === 'rename') await warehousesUpdate(workspace, input.id, { name: input.name })
      else await warehousesSetDefault(workspace, input.id)
    },
    onSuccess: () => client.invalidateQueries({ queryKey: KEYS.dispatchOptions }),
  })
}

export interface DispatchInput {
  lotId: string
  linkId: string
  warehouseId: string
  /** Decimal text as typed; the API checks it. Never a float. */
  quantity: string
}

/** A lot's stock per warehouse (level, reserved, available): display only, the API still refuses an over-send. */
export function useLotStock(lotId: string) {
  return useQuery({
    queryKey: KEYS.lotStock(lotId),
    enabled: lotId !== '',
    queryFn: async () => (await lotsStock(workspaceId(), lotId)).data,
  })
}

export function useDispatch() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: async ({ lotId, linkId, warehouseId, quantity, idempotencyKey }: DispatchInput & { idempotencyKey: string }) =>
      (
        await supplyChainDispatch(
          workspaceId(),
          lotId,
          { link_id: linkId, warehouse_id: warehouseId, quantity },
          idempotent(idempotencyKey),
        )
      ).data,
    onSuccess: (_data, { lotId }) =>
      Promise.all([
        client.invalidateQueries({ queryKey: KEYS.transfers }),
        client.invalidateQueries({ queryKey: KEYS.dispatchOptions }),
        client.invalidateQueries({ queryKey: KEYS.lotStock(lotId) }),
      ]),
  })
}

/**
 * What a new batch of one village and crop can be made of: the harvests the API would accept as
 * lines, the stock-tracked products (with its `suggested_for_crop` hint) and whether the caller
 * may add a raw product. Read once both are chosen.
 */
export function useBatchOptions(villageId: string, cropId: string) {
  return useQuery({
    queryKey: KEYS.batchOptions(villageId, cropId),
    enabled: villageId !== '' && cropId !== '',
    queryFn: async () => (await farmSupplyOptions(workspaceId(), { village_id: villageId, crop_id: cropId })).data,
  })
}

/** A raw product by name; the API fixes the rest (kg, stock-tracked, net 0, off the shop). */
export function useCreateRawProduct() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: async (name: string) => (await farmSupplyRawProduct(workspaceId(), { name })).data,
    onSuccess: () => client.invalidateQueries({ queryKey: ['supplyBatchOptions'] }),
  })
}

/** Buy harvests into a raw lot. The body's `client_ref` is the retry key: a resend replays. */
export function useCreateBatch() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: async (body: CreateBatchRequest & { warehouse_id: string }) => (await farmSupplyCreate(workspaceId(), body)).data,
    onSuccess: () =>
      Promise.all([
        client.invalidateQueries({ queryKey: ['supplyBatchOptions'] }),
        client.invalidateQueries({ queryKey: KEYS.dispatchOptions }),
      ]),
  })
}
