import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { ErrorState } from '@/components/ErrorState'
import { Loading } from '@/components/controls'
import { CONTROL_FIELD } from '@/components/controlStyles'
import { Button } from '@/components/ui/button'
import { apiStatus } from '@/lib/apiError'
import { formatPlainDate, formatTimestamp } from '@/lib/format'
import { localisedField } from '@/lib/names'
import {
  useRequestSurveyCorrection, useSurveySubmission,
  type FarmerSurvey, type SurveyQuestion,
} from '@/features/farmer/useSurveys'

export function AnswerReview({ questions, answers }: { questions: SurveyQuestion[]; answers: Record<string, unknown> }) {
  const { t, i18n } = useTranslation()
  const language = i18n.resolvedLanguage
  const show = (q: SurveyQuestion, answer: unknown) => {
    if (answer == null) return t('surveys.skipped')
    if (typeof answer === 'boolean') return t(answer ? 'surveys.yes' : 'surveys.no')
    if (q.kind === 'date' && typeof answer === 'string') return formatPlainDate(answer)
    if (q.kind === 'single_choice' || q.kind === 'multi_choice') {
      const selected = Array.isArray(answer) ? answer : [answer]
      return selected.map(value => {
        const option = q.options.find(item => item.value === value)
        return option ? localisedField(option, 'label', language) : String(value)
      }).join(', ')
    }
    if (typeof answer !== 'object') return String(answer)
    const capture = answer as { jpeg?: string; captured_at?: string; latitude?: number; longitude?: number; location?: { latitude: number; longitude: number } }
    const { jpeg } = capture
    const coords = capture.location ?? capture
    return (
      <>
        {jpeg && <img className="max-h-48 max-w-full" src={`data:image/jpeg;base64,${jpeg}`} alt={t('surveys.photoPreview')} />}
        {capture.captured_at && <p>{formatTimestamp(capture.captured_at)}</p>}
        {coords.latitude != null && coords.longitude != null && <p>{coords.latitude}, {coords.longitude}</p>}
      </>
    )
  }
  return (
    <dl className="flex min-w-0 flex-col gap-4" data-testid="survey-answer-review">
      {questions.map(q => (
        <div key={q.id} className="wrap-anywhere">
          <dt className="type-body-strong">{q.position}. {localisedField(q, 'prompt', language)}</dt>
          <dd className="whitespace-pre-wrap">{show(q, answers[q.id])}</dd>
        </div>
      ))}
    </dl>
  )
}

export function SubmittedAnswers({ survey, responseId }: { survey: FarmerSurvey; responseId: string }) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  return (
    <section className="flex min-w-0 flex-col gap-3">
      <Button variant="secondary" aria-expanded={open} onClick={() => setOpen(!open)}>
        {t(open ? 'surveys.hideAnswers' : 'surveys.showAnswers')}
      </Button>
      {open && <ResponseDetail survey={survey} responseId={responseId} />}
    </section>
  )
}

function ResponseDetail({ survey, responseId }: { survey: FarmerSurvey; responseId: string }) {
  const { t } = useTranslation()
  const query = useSurveySubmission(survey.id, responseId)
  const request = useRequestSurveyCorrection(survey.id, responseId)
  const [reason, setReason] = useState('')
  if (apiStatus(query.error) === 404) return <p role="status">{t('surveys.respondentOnly')}</p>
  if (query.error) return <ErrorState error={query.error} onRetry={() => void query.refetch()} />
  if (!query.data) return <Loading testId="submission-loading" />
  const { answers, submitted_at, correction_reason } = query.data
  return (
    <>
      <p className="type-note">{t('surveys.submittedOn', { date: formatTimestamp(submitted_at) })}</p>
      <AnswerReview questions={survey.questions.filter(q => Object.hasOwn(answers, q.id))} answers={answers} />
      {correction_reason || request.isSuccess ? (
        <div role="status" className="wrap-anywhere">
          <h3 className="type-body-strong">{t('surveys.correctionSent')}</h3>
          <p>{correction_reason ?? reason}</p>
        </div>
      ) : (
        <form className="flex flex-col gap-2" onSubmit={(event) => {
          event.preventDefault()
          if (reason.trim() && !request.isPending) request.mutate(reason.trim())
        }}>
          <label htmlFor="survey-correction">{t('surveys.correctionReason')}</label>
          <textarea
            id="survey-correction"
            required
            style={CONTROL_FIELD}
            maxLength={1000}
            aria-describedby="survey-correction-note"
            value={reason}
            onChange={(event) => setReason(event.target.value)}
            disabled={request.isPending}
          />
          <p id="survey-correction-note" className="type-note">{t('surveys.correctionNote')}</p>
          <Button variant="secondary" type="submit" disabled={request.isPending || !reason.trim()}>{t('surveys.requestCorrection')}</Button>
          {request.error && <ErrorState error={request.error} />}
        </form>
      )}
    </>
  )
}

/** Speak prompts and choices only. Never fall back to a network voice. */
export function ReadQuestions({ questions }: { questions: SurveyQuestion[] }) {
  const { t, i18n } = useTranslation()
  const language = i18n.resolvedLanguage
  const synth = typeof window !== 'undefined' && typeof window.SpeechSynthesisUtterance === 'function' ? window.speechSynthesis : undefined
  const [voices, setVoices] = useState(() => synth?.getVoices() ?? [])
  const [reading, setReading] = useState(false)
  const speaking = useRef<SpeechSynthesisUtterance | null>(null)
  useEffect(() => {
    if (!synth) return
    const update = () => setVoices(synth.getVoices())
    synth.addEventListener('voiceschanged', update)
    return () => {
      synth.removeEventListener('voiceschanged', update)
      if (speaking.current) synth.cancel()
    }
  }, [synth])
  const voice = voices.find(v => v.localService && v.lang.split('-')[0] === language)
  if (!synth || !voice || !questions.length) return null
  const toggle = () => {
    if (reading) {
      synth.cancel()
      speaking.current = null
      setReading(false)
      return
    }
    const text = questions.map(q => [
      localisedField(q, 'prompt', language),
      ...q.options.map(o => localisedField(o, 'label', language)),
    ].join('. ')).join('. ')
    const utterance = new SpeechSynthesisUtterance(text)
    utterance.voice = voice
    utterance.lang = voice.lang
    utterance.onend = utterance.onerror = () => {
      if (speaking.current !== utterance) return
      speaking.current = null
      setReading(false)
    }
    speaking.current = utterance
    setReading(true)
    synth.speak(utterance)
  }
  return <Button variant="secondary" onClick={toggle}>{t(reading ? 'surveys.stopReading' : 'surveys.readQuestions')}</Button>
}
