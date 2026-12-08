import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'

import { farmCropsCreate, farmCropsList, farmCropsUpdate } from '@verzo/api-client/endpoints/farm-crops'
import type { CreateCropRequest, CropResource, UpdateCropRequest } from '@verzo/api-client/model'

import { workspaceId } from '@/app/workspace'
import { allPages } from '@/features/farmer/pages'

/** Every crop, active or not, by English name: the ops crop list (#2). */
export async function fetchAllCrops(): Promise<CropResource[]> {
  const rows = await allPages((params) => farmCropsList(workspaceId(), params))
  return rows.sort((a, b) => a.name_en.localeCompare(b.name_en))
}

export function useAllCrops() {
  return useQuery({ queryKey: ['crops', 'all'], queryFn: fetchAllCrops })
}

/**
 * Add a crop (no `id`) or change one. Code, names, measure and active are the API's rules; its
 * message is shown at the field. Every crop picker reads `['crops']`, so it is refreshed too.
 */
export function useSaveCrop() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: async (save: { id: string; body: UpdateCropRequest } | { id?: undefined; body: CreateCropRequest }) =>
      (save.id
        ? await farmCropsUpdate(workspaceId(), save.id, save.body)
        : await farmCropsCreate(workspaceId(), save.body as CreateCropRequest)
      ).data,
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: ['crops'] })
      await queryClient.invalidateQueries({ queryKey: ['demand-form-options'] })
    },
  })
}
