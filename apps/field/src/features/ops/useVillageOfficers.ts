import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'

import {
  farmMembershipsCandidates,
  farmMembershipsCreate,
  farmMembershipsList,
  farmMembershipsRevoke,
} from '@verzo/api-client/endpoints/farm-memberships'

import { workspaceId } from '@/app/workspace'
import { allPages } from '@/features/farmer/pages'

const KEY = ['village-officers'] as const

/** Live field-officer roles of the workspace (#3). ops and admin see every role. */
export function useVillageOfficers() {
  return useQuery({
    queryKey: [...KEY, 'roles'],
    queryFn: async () =>
      (await allPages((params) => farmMembershipsList(workspaceId(), params))).filter(
        (m) => m.role === 'field_officer' && m.revoked_at === null,
      ),
  })
}

/** Active workspace members ops or admin may make a field officer. */
export function useOfficerCandidates(enabled: boolean) {
  return useQuery({
    queryKey: [...KEY, 'candidates'],
    queryFn: () => allPages((params) => farmMembershipsCandidates(workspaceId(), params)),
    enabled,
  })
}

/** Grant `field_officer` for one village; who may grant is the API's rule. */
export function useAssignOfficer() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: async ({ userId, villageId }: { userId: string; villageId: string }) =>
      (await farmMembershipsCreate(workspaceId(), { user_id: userId, role: 'field_officer', village_id: villageId })).data,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: KEY }),
  })
}

/** Revoke one officer role; the row stays on the API as history. */
export function useRevokeOfficer() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (membershipId: string) => farmMembershipsRevoke(workspaceId(), membershipId),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: KEY }),
  })
}
