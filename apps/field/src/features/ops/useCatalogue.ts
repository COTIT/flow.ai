import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import {
  farmEquipmentCategoriesCreate,
  farmEquipmentCategoriesList,
  farmEquipmentCreate,
  farmEquipmentUpdate,
  farmEquipmentHistory,
} from '@sayla/api-client/endpoints/farm-equipment'
import { farmLoansCreate, farmLoansUpdate, farmLoansHistory } from '@sayla/api-client/endpoints/farm-loans'
import type { EquipmentCategoryRequest, EquipmentRequest, LoanProductRequest } from '@sayla/api-client/model'

import { workspaceId } from '@/app/workspace'
import type { ResourceKind } from '@/features/farmer/resourceKind'
import { allPages } from '@/features/farmer/pages'
import { queryKeys } from '@/lib/queryKeys'

/**
 * Writes to the resource catalogue (equipment and loan listings) — spec 7.4. Ops and admin may
 * (the API refuses others). The rules — offered to rent or buy, a unique code, figure ranges — are the API's, and its messages
 * are shown. Every create carries the draft's id, so a retry replays (200) instead of adding twice.
 */

export function useEquipmentCategories() {
  const { i18n } = useTranslation()
  const query = useQuery({
    queryKey: queryKeys.equipmentCategories(),
    queryFn: () => {
      const workspace = workspaceId()
      return allPages((params) => farmEquipmentCategoriesList(workspace, { active: true, ...params }))
    },
    staleTime: 5 * 60_000,
  })
  const sw = i18n.resolvedLanguage === 'sw'
  return { ...query, data: query.data?.map((c) => ({ id: c.id, code: c.code, name: sw ? c.name_sw : c.name_en })) }
}

export function useCreateCategory() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: async (body: EquipmentCategoryRequest) => (await farmEquipmentCategoriesCreate(workspaceId(), body)).data,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: queryKeys.equipmentCategories() }),
  })
}

type Version = { id: string; updated_at: string }

function useRefreshListings(kind: ResourceKind, listing?: Version) {
  const client = useQueryClient()
  return async () => {
    const keys: readonly (readonly unknown[])[] = kind === 'equipment'
      ? [queryKeys.equipment('mine'), ...(listing ? [queryKeys.equipmentItem(listing.id), ['request'], ['requests'], ['tower']] : [])]
      : [queryKeys.loanProducts()]
    await Promise.all(keys.map(queryKey => client.invalidateQueries({ queryKey })))
    if (listing) await client.invalidateQueries({ queryKey: ['catalogueHistory', kind, listing.id] })
  }
}

export function useCreateEquipment(listing?: Version) {
  const refresh = useRefreshListings('equipment', listing)
  return useMutation({
    mutationFn: async (body: EquipmentRequest) => (listing
      ? await farmEquipmentUpdate(workspaceId(), listing.id, { values: body, expected_updated_at: listing.updated_at })
      : await farmEquipmentCreate(workspaceId(), body)).data,
    onSuccess: refresh,
    onError: listing ? refresh : undefined,
  })
}

export function useCreateLoanProduct(listing?: Version) {
  const refresh = useRefreshListings('loan', listing)
  return useMutation({
    mutationFn: async (body: LoanProductRequest) => (listing
      ? await farmLoansUpdate(workspaceId(), listing.id, { values: body, expected_updated_at: listing.updated_at })
      : await farmLoansCreate(workspaceId(), body)).data,
    onSuccess: refresh,
    onError: listing ? refresh : undefined,
  })
}

export function useListingStatus(kind: ResourceKind, listing: Version) {
  const refresh = useRefreshListings(kind, listing)
  return useMutation({
    mutationFn: async (is_active: boolean) => {
      const body = { is_active, expected_updated_at: listing.updated_at }
      if (kind === 'equipment') await farmEquipmentUpdate(workspaceId(), listing.id, body)
      else await farmLoansUpdate(workspaceId(), listing.id, body)
    },
    onSettled: refresh,
  })
}

export function useListingHistory(kind: ResourceKind, id: string, page: number) {
  return useQuery({
    queryKey: ['catalogueHistory', kind, id, page],
    queryFn: () => kind === 'equipment'
      ? farmEquipmentHistory(workspaceId(), id, { page })
      : farmLoansHistory(workspaceId(), id, { page }),
  })
}
