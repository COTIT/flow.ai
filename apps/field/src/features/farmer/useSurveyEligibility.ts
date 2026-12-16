import { prepared } from '@/lib/offlineStorage'
import { useQuery } from '@tanstack/react-query'
import { farmSurveysEligibility } from '@sayla/api-client/endpoints/farm-surveys'
import type { Eligibility } from '@sayla/api-client/model'

import { workspaceId } from '@/app/workspace'
import { allPages } from '@/features/farmer/pages'
import { queryKeys } from '@/lib/queryKeys'

export type SurveyEligibility = Eligibility

/**
 * One row per survey the farmer can see: whether their household may answer
 * it, and if not, the API's reason — the same text a submit would refuse
 * with, so the list and the submit can never disagree. Nothing here
 * re-derives eligibility.
 */
export function fetchSurveyEligibility(): Promise<SurveyEligibility[]> {
  return allPages((params) => farmSurveysEligibility(workspaceId(), params))
}

export function useSurveyEligibility() {
  return useQuery({ queryKey: queryKeys.surveyEligibility(), queryFn: () => prepared('eligibility', fetchSurveyEligibility, rows => rows.filter(row => row.eligible)) })
}

/**
 * The Surveys tab badge: surveys this household may answer now. The count is
 * the API's answer; zero renders nothing.
 */
export function useSurveyBadgeCount(): number {
  const { data } = useSurveyEligibility()
  return (data ?? []).filter((row) => row.eligible).length
}


/** A separate key and no offline fallback for another person's eligibility. */
export function useAssistedEligibility(personId: string) {
  return useQuery({
    queryKey: queryKeys.assistedEligibility(personId),
    queryFn: () => allPages((params) => farmSurveysEligibility(workspaceId(), { ...params, assisted_person_id: personId })),
    gcTime: 0,
  })
}
