import { useContext } from 'react'
import { prepared } from '@/lib/offlineStorage'
import { useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query'
import { currenciesList } from '@sayla/api-client/endpoints/currencies'
import {
  farmSurveysAddQuestion,
  farmSurveysClose,
  farmSurveysCopy,
  farmSurveysCorrections,
  farmSurveysDelete,
  farmSurveysSetIncentiveCap,
  farmSurveysSwapQuestions,
  farmSurveysCreate,
  farmSurveysGet,
  farmSurveysList,
  farmSurveysPublish,
  farmSurveysRemoveQuestion,
  farmSurveysReplaceQuestion,
  farmSurveysResults,
  farmSurveysUpdate,
  farmSurveysVouchers,
} from '@sayla/api-client/endpoints/farm-surveys'
import { farmVouchersVoid } from '@sayla/api-client/endpoints/farm-vouchers'
import type {
  CurrencyResource,
  QuestionRequest,
  QuestionResource,
  SurveyRequest,
  SurveyResource,
  SurveyResults,
  SurveyVoucher as SurveyVoucherRow,
} from '@sayla/api-client/model'

import { workspaceId } from '@/app/workspace'
import { allPages } from '@/features/farmer/pages'
import { SurveyRevisionContext } from '@/features/ops/surveys/pageSave'
import type { QuestionKind, StoredOption } from '@/features/ops/surveys/questionOptions'
import { apiStatus } from '@/lib/apiError'
import { isUuid } from '@/lib/ids'
import { queryKeys } from '@/lib/queryKeys'

// The API documents these statuses as strings; they are narrowed here for the status pills.
export type SurveyStatus = 'draft' | 'live' | 'closed'
export type Survey = Omit<SurveyResource, 'status'> & { status: SurveyStatus }
export type SurveyQuestion = QuestionResource
export type SurveyListRow = Survey
export type SurveyResultsData = SurveyResults
export type SurveyVoucher = Omit<SurveyVoucherRow, 'status'> & { status: 'issued' | 'redeemed' | 'void' }
/** A survey body as the forms send it: a blank or unreadable reward goes as null, for the API to refuse. */
export type SurveyBody = Omit<SurveyRequest, 'reward_minor'> & { reward_minor?: number | null }
export type { NumberSummary as NumberSummaryRow, TallyRow } from '@sayla/api-client/model'

/**
 * Surveys, results and vouchers for ops and admin, on the Sayla API.
 *
 * Every figure on these screens is the API's: GET .../results counts
 * responses and vouchers and sums their cash. Nothing here sums or counts
 * rows (business-rules §11). Titles, prompts and option labels arrive in BOTH
 * languages and are chosen at render.
 */

export async function fetchSurveyAdminList(): Promise<SurveyListRow[]> {
  const workspace = workspaceId()
  return (await allPages((params) => farmSurveysList(workspace, params))) as Survey[]
}

export function useSurveyAdminList() {
  return useQuery({ queryKey: queryKeys.surveyAdmin(), queryFn: () => prepared('officer-surveys', fetchSurveyAdminList, rows => rows.filter(row => row.status === 'live')) })
}

export interface SurveyAdminDetail {
  survey: Survey
  questions: SurveyQuestion[]
}

export async function fetchSurveyAdminDetail(surveyId: string): Promise<SurveyAdminDetail | null> {
  // QA #3: a malformed route param reaches "not found", not a 422.
  if (!isUuid(surveyId)) return null
  try {
    const survey = (await farmSurveysGet(workspaceId(), surveyId)).data as Survey
    return { survey, questions: [...survey.questions].sort((a, b) => a.position - b.position) }
  } catch (error) {
    // A 404 is an answer: this survey is not visible to this user.
    if (apiStatus(error) === 404) return null
    throw error
  }
}

export function useSurveyAdminDetail(surveyId: string) {
  return useQuery({
    queryKey: queryKeys.surveyAdminDetail(surveyId),
    queryFn: () => fetchSurveyAdminDetail(surveyId),
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  })
}

/** Counts, cash sums, the option tally and number summaries — all the API's. */
export function useSurveyResults(surveyId: string, enabled = true) {
  return useQuery({
    queryKey: queryKeys.surveyTally(surveyId),
    enabled,
    queryFn: async () => (await farmSurveysResults(workspaceId(), surveyId)).data,
  })
}

/** Every voucher of one survey; the API sends no codes here. */
export function useSurveyVouchers(surveyId: string, enabled = true) {
  return useQuery({
    queryKey: queryKeys.surveyVouchers(surveyId),
    enabled,
    queryFn: async () => {
      const workspace = workspaceId()
      return (await allPages((params) => farmSurveysVouchers(workspace, surveyId, params))) as SurveyVoucher[]
    },
  })
}

/** The workspace's active currencies: a new survey's reward is in one of them. */
export function useCurrencies() {
  return useQuery({
    queryKey: ['currencies'] as const,
    queryFn: async (): Promise<CurrencyResource[]> => {
      const workspace = workspaceId()
      return (await allPages((params) => currenciesList(workspace, params))).filter((c) => c.active)
    },
  })
}

// ── writes ──────────────────────────────────────────────────

/** The invalidation map's "survey write / publish" row. */
async function invalidateSurvey(queryClient: QueryClient, surveyId?: string) {
  await Promise.all([
    queryClient.invalidateQueries({ queryKey: queryKeys.surveyAdmin() }),
    surveyId
      ? queryClient.invalidateQueries({ queryKey: queryKeys.surveyAdminDetail(surveyId) })
      : Promise.resolve(),
    queryClient.invalidateQueries({ queryKey: queryKeys.surveyEligibility() }),
  ])
}

/** A new survey is a draft. The body's client `id` makes a retry return the same survey (200). */
export function useCreateSurvey() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: async (input: SurveyBody) => (await farmSurveysCreate(workspaceId(), input as SurveyRequest)).data,
    onSuccess: () => invalidateSurvey(queryClient),
  })
}

/** A single locked write advances the revision once, including a two-question swap. */
function useSurveyWrite<Input, Result>(
  surveyId: string,
  write: (workspace: string, input: Input, params: { revision: number }) => Promise<Result>,
) {
  const versionRef = useContext(SurveyRevisionContext)
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: async (input: Input) => {
      if (!versionRef) throw new Error('Missing survey revision')
      const revision = versionRef.current
      const result = await write(workspaceId(), input, { revision })
      versionRef.current = revision + 1
      return result
    },
    onSuccess: () => invalidateSurvey(queryClient, surveyId),
  })
}

export function useUpdateSurvey(surveyId: string) {
  return useSurveyWrite(surveyId, async (workspace, patch: SurveyBody, params) =>
    (await farmSurveysUpdate(workspace, surveyId, patch as SurveyRequest, params)).data)
}

export function useSetSurveyStatus(surveyId: string) {
  return useSurveyWrite(surveyId, (workspace, status: 'live' | 'closed', params) =>
    (status === 'live' ? farmSurveysPublish : farmSurveysClose)(workspace, surveyId, params))
}

export function useSetIncentiveCap(survey: Survey) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (minor: number) => farmSurveysSetIncentiveCap(workspaceId(), survey.reward.currency_id, {
      max_minor: minor,
      expected_minor: survey.incentive_cap_minor,
    }),
    onSuccess: () => invalidateSurvey(queryClient, survey.id),
  })
}

export function useSurveyAction(survey: Survey) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: async (action: 'copy' | 'delete') => {
      const params = { revision: survey.revision }
      if (action === 'copy') return (await farmSurveysCopy(workspaceId(), survey.id, params)).data.id
      await farmSurveysDelete(workspaceId(), survey.id, params)
      return null
    },
    onSuccess: () => queryClient.invalidateQueries({ queryKey: queryKeys.surveyAdmin(), exact: true }),
  })
}

export interface QuestionInput {
  id?: string
  position: number
  kind: QuestionKind
  prompt_en: string
  prompt_sw: string
  required: boolean
  show_if?: QuestionRequest['show_if']
  options: StoredOption[]
}

function questionBody(input: Omit<QuestionInput, 'id'>): QuestionRequest {
  return {
    position: input.position,
    kind: input.kind,
    prompt_en: input.prompt_en.trim(),
    prompt_sw: input.prompt_sw?.trim() || null,
    required: input.required,
    ...(input.show_if && { show_if: input.show_if }),
    options: input.options as QuestionRequest['options'],
  }
}

export function useSaveQuestion(surveyId: string) {
  return useSurveyWrite(surveyId, async (workspace, { id, ...input }: QuestionInput, params) => {
    if (id) {
      await farmSurveysReplaceQuestion(workspace, surveyId, id, questionBody(input), params)
      return { id }
    }
    return (await farmSurveysAddQuestion(workspace, surveyId, questionBody(input), params)).data
  })
}

export function useRemoveQuestion(surveyId: string) {
  return useSurveyWrite(surveyId, (workspace, questionId: string, params) =>
    farmSurveysRemoveQuestion(workspace, surveyId, questionId, params))
}

export function useSwapQuestions(surveyId: string) {
  return useSurveyWrite(surveyId, (workspace, { first, second }: { first: SurveyQuestion; second: SurveyQuestion }, params) =>
    farmSurveysSwapQuestions(workspace, surveyId, { first: first.id, second: second.id }, params))
}

/** Unredeemed vouchers only, a reason required, ops/admin only — all the API's rules. */
export function useVoidVoucher(surveyId: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: ({ voucherId, reason }: { voucherId: string; reason: string }) =>
      farmVouchersVoid(workspaceId(), voucherId, { reason }),
    onSuccess: async (_data, { voucherId }) => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: queryKeys.surveyVouchers(surveyId) }),
        queryClient.invalidateQueries({ queryKey: queryKeys.surveyTally(surveyId) }),
        queryClient.invalidateQueries({ queryKey: queryKeys.surveyAdmin() }),
        queryClient.invalidateQueries({ queryKey: queryKeys.voucherTimeline(voucherId) }),
        queryClient.invalidateQueries({ queryKey: ['redemptionLog'] }),
      ])
    },
  })
}

export function useSurveyCorrections(surveyId: string) {
  return useQuery({
    queryKey: queryKeys.surveyCorrections(surveyId),
    queryFn: () => allPages((params) => farmSurveysCorrections(workspaceId(), surveyId, params)),
    gcTime: 0,
  })
}
