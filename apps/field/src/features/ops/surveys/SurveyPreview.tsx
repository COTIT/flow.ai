import { useEffect, useId, useMemo, useState } from 'react'
import { I18nextProvider, useTranslation } from 'react-i18next'

import { ProductNote } from '@/components/controls'
import { Button } from '@/components/ui/button'
import { QuestionField } from '@/features/farmer/SurveyScreen'
import { SurveyFacts, SurveyIncentive } from '@/features/farmer/SurveysListScreen'
import { farmerSurveyOf } from '@/features/farmer/useSurveys'
import type { Survey } from '@/features/ops/surveys/useSurveyAdmin'
import { localisedField } from '@/lib/names'

type Language = 'en' | 'sw'

/**
 * "Preview as farmer" (QA #29): the farmer's survey screen, phone-sized, in
 * English or Swahili. Taps stay in this dialog; nothing is sent or saved.
 */
export function SurveyPreview({ survey, onClose }: { survey: Survey; onClose: () => void }) {
  const { t, i18n } = useTranslation()
  const [language, setLanguage] = useState<Language>('sw')
  // A copy of i18next in the chosen language: the rest of the app keeps its own.
  const preview = useMemo(() => i18n.cloneInstance({ lng: language, initAsync: false }), [i18n, language])
  const titleId = useId()

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [onClose])

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-2 sm:p-4"
      style={{ background: 'rgba(18, 31, 42, .42)' }}
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose()
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        data-testid="survey-preview"
        className="flex max-h-full w-full flex-col"
        style={{
          maxWidth: 390,
          height: 'min(760px, 100%)',
          border: '1px solid var(--rule)',
          borderRadius: 'var(--radius-card)',
          background: 'var(--sand)',
          boxShadow: '0 18px 50px rgba(18, 31, 42, .22)',
        }}
      >
        <div className="flex flex-wrap items-center justify-between gap-2 px-4 py-3" style={{ borderBottom: '1px solid var(--rule)' }}>
          <h2 id={titleId} style={{ fontSize: 16, fontWeight: 700 }}>
            {t('surveyAdmin.previewTitle')}
          </h2>
          <div role="group" aria-label={t('a11y.language')} className="flex gap-1">
            {(['en', 'sw'] as const).map((lng) => (
              <Button
                key={lng}
                type="button"
                size="sm"
                variant={language === lng ? 'primary' : 'ghost'}
                aria-pressed={language === lng}
                data-testid={`survey-preview-${lng}`}
                onClick={() => setLanguage(lng)}
              >
                {t(`language.${lng}`)}
              </Button>
            ))}
          </div>
        </div>
        <p className="type-note px-4 pt-2" style={{ color: 'var(--ink-2)' }}>
          {t('surveyAdmin.previewNote')}
        </p>
        <div className="min-h-0 flex-1 overflow-y-auto px-4 py-3" lang={language}>
          <I18nextProvider i18n={preview}>
            <FarmerView survey={survey} />
          </I18nextProvider>
        </div>
        <div className="px-4 py-3" style={{ borderTop: '1px solid var(--rule)' }}>
          <Button type="button" variant="secondary" className="w-full" data-testid="survey-preview-close" onClick={onClose}>
            {t('surveyAdmin.previewClose')}
          </Button>
        </div>
      </div>
    </div>
  )
}

/** The farmer screen's parts, with answers held here only. */
function FarmerView({ survey: admin }: { survey: Survey }) {
  const { t, i18n } = useTranslation()
  const language = i18n.resolvedLanguage
  const survey = farmerSurveyOf(admin)
  const [answers, setAnswers] = useState<Record<string, string>>({})
  const description = localisedField(survey, 'description', language)

  return (
    <section className="flex flex-col gap-4">
      <header className="flex flex-col gap-2.5">
        <h1 className="type-screen-title" style={{ textWrap: 'balance' }}>
          {localisedField(survey, 'title', language)}
        </h1>
        {description && (
          <p className="type-body" style={{ color: 'var(--ink-2)', textWrap: 'pretty' }}>
            {description}
          </p>
        )}
        <SurveyIncentive reward={survey.reward} />
        <SurveyFacts survey={survey} />
      </header>
      {survey.questions.map((question) => (
        <QuestionField
          key={question.id}
          question={question}
          value={answers[question.id] ?? ''}
          onChange={(value) => setAnswers((a) => ({ ...a, [question.id]: value }))}
          language={language}
        />
      ))}
      <ProductNote>{t('surveys.onceNote')}</ProductNote>
      <Button type="button" variant="primary" size="lg" className="w-full font-semibold" disabled data-testid="survey-preview-submit">
        {t('surveys.submit')}
      </Button>
    </section>
  )
}
