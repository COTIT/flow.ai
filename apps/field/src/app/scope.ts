import { useQuery } from '@tanstack/react-query'
import { farmVillagesList } from '@sayla/api-client/endpoints/farm-villages'

import { fetchSession } from '@/app/session'
import { allPages } from '@/features/farmer/pages'
import { queryKeys } from '@/lib/queryKeys'

export interface ScopeNames {
  villages: Record<string, string>
  positions?: Record<string, [number, number]>
  /** Sayla workspaces (RUAHA projects). */
  projects: Record<string, string>
}

/**
 * Village and workspace names, for labelling a membership's scope. Workspace
 * names come with the caller's roles; villages are read per workspace, since
 * ops and admin cover villages their role row does not name.
 */
export async function fetchScopeNames(): Promise<ScopeNames> {
  const session = await fetchSession()
  const projects: Record<string, string> = {}
  for (const m of session?.me.memberships ?? []) projects[m.workspace_id] = m.display_name

  // A failed read throws: labelling a membership "no village" because a query
  // broke would misdescribe someone's access.
  const pages = await Promise.all(
    Object.keys(projects).map((workspace) => allPages(params => farmVillagesList(workspace, params))),
  )
  const villages: Record<string, string> = {}
  const positions: Record<string, [number, number]> = {}
  for (const page of pages) for (const v of page) {
    villages[v.id] = v.name
    if (v.latitude != null && v.longitude != null) positions[v.id] = [Number(v.latitude), Number(v.longitude)]
  }
  return { villages, projects, positions }
}

export function useScopeNames() {
  return useQuery({
    queryKey: queryKeys.villages(),
    queryFn: fetchScopeNames,
    // Config data, effectively static for a session.
    staleTime: 5 * 60_000,
  })
}
