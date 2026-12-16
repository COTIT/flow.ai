import { useMutation, useQueries, useQuery, useQueryClient } from '@tanstack/react-query'
import { z } from 'zod'
import { farmSurveysAnswer, farmSurveysGet, farmSurveysSubmission, farmSurveysRequestCorrection } from '@sayla/api-client/endpoints/farm-surveys'
import type { Money, QuestionOption, QuestionResource, Submitted, SurveyResource } from '@sayla/api-client/model'

import { prepared, writeOptions } from '@/lib/offlineStorage'
import { sendOrQueue } from '@/lib/outbox'
import { workspaceId } from '@/app/workspace'
import { useSurveyEligibility, type SurveyEligibility } from '@/features/farmer/useSurveyEligibility'
import { useFarmerVouchers, type FarmerVoucher } from '@/features/farmer/useVouchers'
import type { QuestionKind } from '@/features/ops/surveys/questionOptions'
import { apiStatus } from '@/lib/apiError'
import { isUuid } from '@/lib/ids'
import { queryKeys } from '@/lib/queryKeys'

export type { QuestionKind as SurveyQuestionKind } from '@/features/ops/surveys/questionOptions'

/** An option as authored. Swahili is null until a native reviewer supplies it. */
export type SurveyOption = QuestionOption

export type SurveyQuestion = Omit<QuestionResource, 'kind'> & { kind: QuestionKind }

/** An eligible questionnaire must have a first visible prompt, even in an offline snapshot. */
export function hasSurveyQuestions(questions: QuestionResource[]) {
  return Array.isArray(questions) && questions.every(q => Array.isArray(q?.options)) && questions.some(q => !q.show_if)
}

/**
 * One survey as a farmer answers it: both languages cached, neither chosen —
 * `localisedField` picks at render. The reward is the API's Money.
 */
export interface FarmerSurvey {
  id: string
  revision: number
  title_en: string
  title_sw: string | null
  description_en: string | null
  description_sw: string | null
  reward: Money
  closes_at: string | null
  status: string
  questions: SurveyQuestion[]
}

/**
 * One survey and its live questions, in position order (the API orders them
 * and leaves deleted ones out). `null` when the API says 404: not visible to
 * this household, or not a survey.
 */
export async function fetchSurvey(surveyId: string): Promise<FarmerSurvey | null> {
  // A malformed route param reaches the same "not found" as an id matching nothing (QA #3).
  if (!isUuid(surveyId)) return null
  try {
    return farmerSurveyOf((await farmSurveysGet(workspaceId(), surveyId)).data)
  } catch (error) {
    if (apiStatus(error) === 404) return null
    throw error
  }
}

/** The API's survey as a farmer reads it; also the ops "Preview as farmer" (QA #29). */
export function farmerSurveyOf(data: SurveyResource): FarmerSurvey {
  return {
    id: data.id,
    revision: data.revision,
    title_en: data.title_en,
    title_sw: data.title_sw,
    description_en: data.description_en,
    description_sw: data.description_sw,
    reward: data.reward,
    closes_at: data.closes_at,
    status: data.status,
    questions: data.questions.map((q) => ({ ...q, kind: q.kind as QuestionKind })),
  }
}

export function useSurvey(surveyId: string) {
  return useQuery({ queryKey: queryKeys.survey(surveyId), queryFn: () => prepared('survey:' + surveyId, () => fetchSurvey(surveyId)) })
}

/** How a survey reads on the list. */
export type SurveyCardState = 'new' | 'answered' | 'unavailable'

export interface SurveyListRow {
  survey: FarmerSurvey
  state: SurveyCardState
  /** The API's sentence for why this household cannot answer. */
  reason: string | null
  voucherId: string | null
  voucher: FarmerVoucher | null
}

const RANK: Record<SurveyCardState, number> = { new: 0, answered: 1, unavailable: 2 }

function stateOf(row: SurveyEligibility): SurveyCardState {
  if (row.eligible) return 'new'
  if (row.response_id || row.voucher_id) return 'answered'
  return 'unavailable'
}

function closesAt(survey: FarmerSurvey): number {
  return survey.closes_at ? Date.parse(survey.closes_at) : Number.POSITIVE_INFINITY
}

/**
 * Eligibility joined to the survey rows and the household's vouchers.
 *
 * Nothing here decides who may answer: `eligible` and `reason` are the
 * API's, the same text a submit would refuse with. A survey
 * the eligibility list names but GET answers 404 for is left out — zero rows is an answer.
 *
 * Order: surveys to answer now, then answered ones, then the rest; within
 * each, the one closing soonest first.
 */
export function buildSurveyList(
  eligibility: SurveyEligibility[],
  surveys: Map<string, FarmerSurvey | null>,
  vouchers: FarmerVoucher[],
): SurveyListRow[] {
  const voucherById = new Map(vouchers.map((voucher) => [voucher.id, voucher]))

  return eligibility
    .flatMap((row) => {
      const survey = surveys.get(row.survey_id)
      if (!survey) return []
      return [
        {
          survey,
          state: stateOf(row),
          reason: row.reason,
          voucherId: row.voucher_id,
          voucher: row.voucher_id ? (voucherById.get(row.voucher_id) ?? null) : null,
        },
      ]
    })
    .sort(
      (a, b) =>
        RANK[a.state] - RANK[b.state] ||
        closesAt(a.survey) - closesAt(b.survey) ||
        a.survey.title_en.localeCompare(b.survey.title_en),
    )
}

/**
 * The farmer's survey list: eligibility, each survey (cached under
 * `survey(id)`, so opening one is instant), and the household's vouchers for
 * the status of each answered survey.
 */
export function useSurveyList() {
  const eligibility = useSurveyEligibility()
  const rows = eligibility.data ?? []
  const surveys = useQueries({
    queries: rows.map((row) => ({
      queryKey: queryKeys.survey(row.survey_id),
      queryFn: () => fetchSurvey(row.survey_id),
    })),
  })
  const vouchers = useFarmerVouchers()

  const isLoading =
    eligibility.isLoading || vouchers.isLoading || surveys.some((query) => query.isLoading)
  const error: Error | null =
    eligibility.error ?? surveys.find((query) => query.error)?.error ?? vouchers.error ?? null

  const data =
    isLoading || error
      ? undefined
      : buildSurveyList(
          rows,
          new Map(rows.map((row, index) => [row.survey_id, surveys[index]?.data ?? null])),
          vouchers.data ?? [],
        )

  const refetch = () => {
    void eligibility.refetch()
    void vouchers.refetch()
    for (const query of surveys) void query.refetch()
  }

  return { data, isLoading, error, refetch }
}

/**
 * The database's refusal reasons are plain lowercase English sentences, and
 * they are shown as written. Only the first letter is raised, for display.
 */
export function sentence(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1)
}

/**
 * A multi-choice answer in the string-valued draft: a JSON array, because an
 * option value may itself contain a comma.
 */
export function writeChoices(values: string[]): string {
  return JSON.stringify(values)
}

export function readChoices(raw: string | undefined): string[] {
  if (!raw) return []
  try {
    const parsed: unknown = JSON.parse(raw)
    return Array.isArray(parsed) ? parsed.filter((v): v is string => typeof v === 'string') : []
  } catch {
    return []
  }
}

/** `answers`, keyed by question id. */
export type SurveyAnswers = Record<string, string | string[] | boolean | Record<string, unknown>>

const locationSchema = z.object({
  latitude: z.number().min(-90).max(90),
  longitude: z.number().min(-180).max(180),
})
const photoSchema = z.object({
  jpeg: z.base64().min(1).max(400_000),
  captured_at: z.iso.datetime({ offset: true }),
  location: locationSchema.optional(),
})

/** Device drafts store captures as strings. A damaged answer stays available for explicit removal. */
export function readCapture(raw: string, photo: boolean) {
  if (!raw) return
  try {
    return (photo ? photoSchema : locationSchema).safeParse(JSON.parse(raw)).data
  } catch {
    return undefined
  }
}

/** Skip stale descendant answers too when an earlier branch changes. */
export function visibleQuestions(questions: SurveyQuestion[], values: Record<string, string | undefined>) {
  const visible = new Map<string, QuestionKind>()
  return questions.filter((q) => {
    if (q.show_if) {
      const { question_id: id, value } = q.show_if
      if (!visible.has(id)) return false
      const matches = visible.get(id) === 'multi_choice'
        ? readChoices(values[id]).includes(value)
        : values[id] === value
      if (!matches) return false
    }
    visible.set(q.id, q.kind)
    return true
  })
}

/**
 * The draft's strings, in the JSON shape each kind takes.
 *
 * Unanswered questions are omitted — required or not. Whether a required
 * question may be skipped, an option is listed or "12,5" is a number is the
 * database's decision, and its refusal names the question; a copy of those
 * rules here would drift from the one that counts.
 */
export function toSurveyAnswers(
  questions: SurveyQuestion[],
  values: Record<string, string | undefined>,
): SurveyAnswers | null {
  const answers: SurveyAnswers = {}
  for (const question of visibleQuestions(questions, values)) {
    const raw = values[question.id] ?? ''
    switch (question.kind) {
      case 'photo':
      case 'location':
        if (raw) {
          const capture = readCapture(raw, question.kind === 'photo')
          if (!capture) return null
          answers[question.id] = capture
        }
        break
      case 'multi_choice': {
        const chosen = readChoices(raw)
        if (chosen.length > 0) answers[question.id] = chosen
        break
      }
      case 'yes_no':
        if (raw === 'yes') answers[question.id] = true
        else if (raw === 'no') answers[question.id] = false
        break
      default:
        // single_choice, number, text: sent as typed. The database trims and
        // parses; blank is unanswered.
        if (raw.trim() !== '') answers[question.id] = raw
    }
  }
  return answers
}

/** `replayed`: a retry of an earlier save with the same `client_ref`; the same voucher comes back. */
export type SurveySubmitResult = Submitted

/**
 * One call answers the survey and issues the voucher. `clientRef` makes it
 * idempotent: a retry after a timeout replays the first save's voucher
 * instead of being refused as a second answer. A refusal rejects with the
 * API error; its sentence is shown as written.
 */
export async function submitSurvey(
  surveyId: string,
  answers: SurveyAnswers,
  clientRef: string,
  assistedPersonId?: string,
): Promise<SurveySubmitResult> {
  const body = { answers, client_ref: clientRef, ...(assistedPersonId ? { assisted_person_id: assistedPersonId, farmer_consented: true } : {}) }
  return sendOrQueue({ kind: 'survey', surveyId, body }, async scope =>
    (await farmSurveysAnswer(scope?.workspace ?? workspaceId(), surveyId, body, ...writeOptions(scope))).data)
}

export function useSubmitSurvey(surveyId: string, assistedPersonId?: string) {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: ({ answers, clientRef }: { answers: SurveyAnswers; clientRef: string }) =>
      submitSurvey(surveyId, answers, clientRef, assistedPersonId),
    onSuccess: async (result) => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: queryKeys.surveyEligibility() }),
        queryClient.invalidateQueries({ queryKey: queryKeys.farmerVouchers() }),
        queryClient.invalidateQueries({ queryKey: queryKeys.voucherTimeline(result.voucher_id) }),
      ])
    },
  })
}

/** Private answers are fetched on demand and never placed in prepared offline data. */
export function useSurveySubmission(surveyId: string, responseId: string) {
  return useQuery({
    queryKey: queryKeys.surveySubmission(surveyId, responseId),
    queryFn: async () => (await farmSurveysSubmission(workspaceId(), surveyId, responseId)).data,
    gcTime: 0,
    retry: false,
  })
}

export function useRequestSurveyCorrection(surveyId: string, responseId: string) {
  const client = useQueryClient()
  return useMutation({
    mutationFn: (reason: string) => farmSurveysRequestCorrection(workspaceId(), surveyId, responseId, { reason }),
    onSuccess: () => Promise.all([
      client.invalidateQueries({ queryKey: queryKeys.surveySubmission(surveyId, responseId) }),
      client.invalidateQueries({ queryKey: queryKeys.surveyCorrections(surveyId) }),
    ]),
  })
}
