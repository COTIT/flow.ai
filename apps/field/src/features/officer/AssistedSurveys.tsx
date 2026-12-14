import { useState } from 'react'
import { useTranslation } from 'react-i18next'

import { useSession } from '@/app/session'
import { ErrorState } from '@/components/ErrorState'
import { Loading } from '@/components/controls'
import { Button } from '@/components/ui/button'
import { SurveyAnswerForm } from '@/features/farmer/SurveyScreen'
import { SurveyFacts, SurveyIncentive } from '@/features/farmer/SurveysListScreen'
import { farmerSurveyOf, useSubmitSurvey } from '@/features/farmer/useSurveys'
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
  const [selected, setSelected] = useState('')
  if (query.isLoading) return <Loading testId="assisted-loading" />
  if (query.error) return <ErrorState error={query.error} onRetry={() => void query.refetch()} />
  const surveys = (query.data ?? []).filter((s) => s.status === 'live' && (!s.village_id || s.village_id === villageId))
  const survey = surveys.find((s) => s.id === selected)
  if (!surveys.length) return <p>{t('surveys.emptyTitle')}</p>
  return (
    <>
      {survey ? (
        <AssistedForm key={survey.id} personId={personId} survey={survey} />
      ) : surveys.map((s) => (
        <Button key={s.id} type="button" variant="secondary" onClick={() => setSelected(s.id)}>
          {localisedField(s, 'title', i18n.resolvedLanguage)}
        </Button>
      ))}
    </>
  )
}

function AssistedForm({ personId, survey }: { personId: string; survey: Survey }) {
  const { t, i18n } = useTranslation()
  const submit = useSubmitSurvey(survey.id, personId)
  const farmer = farmerSurveyOf(survey)
  if (submit.data) return <p role="status">{t('surveys.assistedDone')}</p>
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
