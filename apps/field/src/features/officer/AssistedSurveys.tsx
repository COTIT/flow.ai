import { useState } from 'react'
import { useTranslation } from 'react-i18next'

import { useSession } from '@/app/session'
import { ErrorState } from '@/components/ErrorState'
import { Loading } from '@/components/controls'
import { Button } from '@/components/ui/button'
import { useAssistedEligibility } from '@/features/farmer/useSurveyEligibility'
import { SurveyAnswerForm } from '@/features/farmer/SurveyScreen'
import { SurveyFacts, SurveyIncentive } from '@/features/farmer/SurveysListScreen'
import { farmerSurveyOf, hasSurveyQuestions, useSubmitSurvey } from '@/features/farmer/useSurveys'
import { useSurveyAdminList, type Survey } from '@/features/ops/surveys/useSurveyAdmin'
import { localisedField } from '@/lib/names'

type Respondent = { personId: string; villageId: string }

export function AssistedSurveys({ personId, villageId }: Respondent) {
  const { t } = useTranslation()
  const { data } = useSession()
  const [open, setOpen] = useState(false)
  if (!data?.memberships?.some((m) => m.role === 'field_officer' && m.village_id === villageId && !m.revoked_at)) return null
  return (
    <section className="flex max-w-lg flex-col gap-3">
      <Button type="button" variant="secondary" aria-expanded={open} onClick={() => setOpen(!open)}>
        {t(open ? 'common.close' : 'surveys.assist')}
      </Button>
      {open && <SurveyPicker key={personId} personId={personId} villageId={villageId} />}
    </section>
  )
}

function SurveyPicker({ personId, villageId }: Respondent) {
  const { t, i18n } = useTranslation()
  const query = useSurveyAdminList()
  const eligibility = useAssistedEligibility(personId)
  const [selected, setSelected] = useState('')
  if (query.isLoading || eligibility.isLoading) return <Loading testId="assisted-loading" />
  if (query.error) return <ErrorState error={query.error} onRetry={() => void query.refetch()} />
  if (eligibility.error) return <ErrorState error={eligibility.error} onRetry={() => void eligibility.refetch()} />
  const allowed = new Set(eligibility.data?.filter(row => row.eligible).map(row => row.survey_id))
  const surveys = (query.data ?? []).filter((s) => allowed.has(s.id) && s.status === 'live' && (!s.village_id || s.village_id === villageId))
  // Keep the receipt mounted after submission invalidates eligibility.
  const survey = query.data?.find((s) => s.id === selected)
  if (survey && !hasSurveyQuestions(survey.questions)) {
    return <ErrorState error={new Error(t('surveys.incomplete'))} onRetry={() => void query.refetch()} />
  }
  if (!survey && !surveys.length) return <p>{t('surveys.emptyTitle')}</p>
  return (
    <>
      {survey ? (
        <AssistedForm key={`${survey.id}:${survey.revision}`} personId={personId} survey={survey} eligible={allowed.has(survey.id)} />
      ) : surveys.map((s) => (
        <Button key={s.id} type="button" variant="secondary" onClick={() => setSelected(s.id)}>
          {localisedField(s, 'title', i18n.resolvedLanguage)}
        </Button>
      ))}
    </>
  )
}

function AssistedForm({ personId, survey, eligible }: { personId: string; survey: Survey; eligible: boolean }) {
  const { t, i18n } = useTranslation()
  const submit = useSubmitSurvey(survey.id, personId)
  const farmer = farmerSurveyOf(survey)
  if (submit.data) return <p role="status">{t('surveys.assistedDone')}</p>
  if (!eligible && !submit.isPending) return <p role="status">{t('surveys.notAvailable')}</p>
  return (
    <>
      <h2 className="type-section">{localisedField(survey, 'title', i18n.resolvedLanguage)}</h2>
      <SurveyIncentive reward={survey.reward} />
      <p>{localisedField(survey, 'description', i18n.resolvedLanguage)}</p>
      <SurveyFacts survey={farmer} />
      <SurveyAnswerForm survey={farmer} submit={submit} assistedPersonId={personId} />
    </>
  )
}
