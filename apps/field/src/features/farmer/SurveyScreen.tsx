import { useCallback, useEffect, useState, type CSSProperties, type ReactNode } from 'react'
import { Link, getRouteApi } from '@tanstack/react-router'
import { ArrowLeft } from 'lucide-react'
import { Notice } from '@sayla/ui/components/notice'
import { useTranslation } from 'react-i18next'

import { QueuedForm } from '@/app/OfflineStatus'
import { useQueuedForm } from '@/lib/useQueuedForm'
import { ConfirmDialog } from '@/components/ConfirmDialog'
import { ReadQuestions, SubmittedAnswers, AnswerReview } from '@/features/farmer/SurveyReview'
import { SurveyCapture } from '@/features/farmer/SurveyCapture'
import { EmptyState } from '@/components/EmptyState'
import { ErrorState } from '@/components/ErrorState'
import { FormDraftStatus } from '@/components/FormDraftStatus'
import { CONTROL_FIELD } from '@/components/controlStyles'
import { Loading, ProductNote } from '@/components/controls'
import { BangMark } from '@/components/marks'
import { Button } from '@/components/ui/button'
import { SurveyFacts, SurveyIncentive } from '@/features/farmer/SurveysListScreen'
import { VoucherCard } from '@/features/farmer/VoucherCard'
import { useSurveyEligibility } from '@/features/farmer/useSurveyEligibility'
import {
  hasSurveyQuestions,
  readChoices,
  sentence,
  toSurveyAnswers,
  useSubmitSurvey,
  useSurvey,
  writeChoices,
  visibleQuestions,
  type FarmerSurvey,
  type SurveyQuestion,
} from '@/features/farmer/useSurveys'
import { apiStatus } from '@/lib/apiError'
import { finishDraftWhenSaved } from '@/lib/drafts'
import { humanizeDbError } from '@/lib/errors'
import { dbReasonText } from '@/lib/dbMessages'
import { localisedField } from '@/lib/names'
import { usePersistentForm } from '@/lib/usePersistentForm'

const route = getRouteApi('/_farmer/farm/surveys/$surveyId')

/**
 * `/farm/surveys/$surveyId` — one survey, in whichever state the database
 * says this household is in:
 *
 *   answered      the voucher it earned the household
 *   eligible      the answer form
 *   neither       the database's reason, and no form
 *
 * Nothing here re-derives eligibility, required answers or option validity.
 * The API's submit refuses with the same reasons the list shows, checks every
 * answer, and names the question in its refusal — which is shown as written.
 */
export function SurveyScreen() {
  const { surveyId } = route.useParams()
  const { t, i18n } = useTranslation()
  const language = i18n.resolvedLanguage
  const eligibility = useSurveyEligibility()
  const query = useSurvey(surveyId)
  const submit = useSubmitSurvey(surveyId)

  const error = query.error ?? eligibility.error
  if (error) {
    return (
      <ErrorState
        error={error}
        onRetry={() => {
          void query.refetch()
          void eligibility.refetch()
        }}
      />
    )
  }
  if (query.isLoading || eligibility.isLoading) return <Loading testId="survey-loading" />

  const survey = query.data
  const row = eligibility.data?.find((r) => r.survey_id === surveyId)

  // Zero rows is an answer: not visible to this household, or not a survey.
  if (!survey || !row) {
    return (
      <Shell>
        <EmptyState title={t('surveys.notFound')} />
      </Shell>
    )
  }

  // A voucher from the submit that just returned wins over an eligibility
  // row that has not been refetched yet.
  const voucherId = submit.data?.voucher_id ?? row.voucher_id
  const responseId = submit.data?.response_id ?? row.response_id
  if (!Array.isArray(survey.questions) || (row.eligible && !voucherId && !hasSurveyQuestions(survey.questions))) {
    return <ErrorState error={new Error(t('surveys.incomplete'))} onRetry={() => void query.refetch()} />
  }
  const description = localisedField(survey, 'description', language)

  return (
    <Shell>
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

      {voucherId ? (
        <VoucherCard voucherId={voucherId} />
      ) : row.eligible ? (
        <SurveyAnswerForm key={`${survey.id}:${survey.revision}`} survey={survey} submit={submit} />
      ) : row.response_id ? (
        <p data-testid="survey-answered" className="type-body-strong">
          {t('surveys.answered')}
        </p>
      ) : (
        <p
          data-testid="survey-blocked"
          className="type-body-strong px-3.5 py-3"
          style={{
            border: '1px solid var(--rule-2)',
            borderRadius: 'var(--radius-card)',
            background: 'var(--sand-2)',
            color: 'var(--ink)',
            textWrap: 'pretty',
          }}
        >
          {row.reason ? dbReasonText(t, row.reason) : t('surveys.notAvailable')}
        </p>
      )}
      {responseId && <SubmittedAnswers key={responseId} survey={survey} responseId={responseId} />}
    </Shell>
  )
}

function Shell({ children }: { children: ReactNode }) {
  const { t } = useTranslation()
  return (
    <section data-testid="survey-screen" className="flex max-w-lg flex-col gap-4">
      <Link
        to="/farm/surveys"
        data-testid="survey-back"
        className="inline-flex min-h-11 items-center gap-2 self-start font-semibold"
        style={{ color: 'var(--primary-ink)' }}
      >
        <ArrowLeft aria-hidden size={16} strokeWidth={2.25} />
        {t('surveys.title')}
      </Link>
      {children}
    </section>
  )
}

type SubmitMutation = ReturnType<typeof useSubmitSurvey>

/**
 * The answers, as a draft that survives a reload (business-rules §12).
 *
 * Mounted only once the questions are known, so the draft's shape — one
 * string per question id — is fixed from its first render. The draft's
 * `clientRef` is the submit's `client_ref`: a submit retried after a timeout,
 * or after a reload, replays the first save's voucher instead of being
 * refused as a second answer.
 */
export function SurveyAnswerForm({ survey, submit, assistedPersonId }: {
  survey: FarmerSurvey
  submit: SubmitMutation
  assistedPersonId?: string
}) {
  const { t, i18n } = useTranslation()
  const language = i18n.resolvedLanguage
  const [defaults] = useState(() =>
    Object.fromEntries(survey.questions.map((question) => [question.id, ''])),
  )
  const [consented, setConsented] = useState(false)
  const [reviewing, setReviewing] = useState(false)
  const [discarding, setDiscarding] = useState(false)
  const [savingDraft, setSavingDraft] = useState(false)
  const [savedDraft, setSavedDraft] = useState(false)
  const [tooLarge, setTooLarge] = useState(false)
  const [capturing, setCapturing] = useState(0)
  const captureBusy = useCallback((pending: boolean) => setCapturing((count) => count + (pending ? 1 : -1)), [])
  const key = assistedPersonId ? `${survey.id}:${assistedPersonId}` : survey.id
  const draft = usePersistentForm<Record<string, string>>('survey-answers', key, defaults, undefined, {
    // Pre-revision live surveys were already frozen. Preserve their existing device drafts.
    version: survey.revision > 1 ? String(survey.revision) : undefined,
  })
  const queued = useQueuedForm(draft.clientRef)
  const {
    handleSubmit,
    formState: { isSubmitting },
  } = draft

  /**
   * The promise is returned, not voided, so react-hook-form's `isSubmitting`
   * holds for the whole round trip and a second tap cannot answer twice. The
   * draft clears only once the database has confirmed the save; any other
   * outcome keeps it, and shows through the mutation's error.
   */
  const onSubmit = handleSubmit((values) => {
    if (!reviewing || !draft.ready || capturing > 0 || (assistedPersonId && !consented)) return
    setReviewing(false)
    const answers = toSurveyAnswers(survey.questions, values)
    if (!answers) return
    // Reserve space for client_ref and assisted metadata in the route's 2 MiB limit.
    if (new Blob([JSON.stringify(answers)]).size > 2 * 1024 * 1024 - 256) {
      setTooLarge(true)
      return
    }
    return finishDraftWhenSaved(
      submit.mutateAsync({
        answers,
        clientRef: draft.clientRef,
      }),
      draft.finish,
    )
  })

  const busy = submit.isPending || isSubmitting || savingDraft
  const allowed = !assistedPersonId || consented
  const questions = allowed ? visibleQuestions(survey.questions, draft.values) : survey.questions
  const answers = allowed && draft.ready ? toSurveyAnswers(survey.questions, draft.values) : null
  const draftDisabled = !draft.ready || busy || capturing > 0 || !allowed
  const disabled = draftDisabled || !answers
  useEffect(() => {
    if (reviewing) document.getElementById('survey-review-title')?.focus()
  }, [reviewing])
  // The database names the question it refuses ("question 3 is required"): that refusal is shown
  // there, and goes once that answer changes. Any other refusal stays below the form.
  const refusal = submit.error ? refusalOf(submit.error, t) : null
  const refusedId = refusal?.position ? survey.questions.find((q) => String(q.position) === refusal.position)?.id : undefined
  useEffect(() => {
    if (!refusedId) return
    const id = `survey-q-${refusedId}`
    ;(document.getElementById(id) ?? document.getElementsByName(id)[0])?.focus()
  }, [submit.error, refusedId])

  if (queued) return <QueuedForm clientRef={draft.clientRef} />
  if (reviewing && answers) {
    return (
      <form data-testid="survey-form" className="flex flex-col gap-4" onSubmit={onSubmit}>
        <h2 id="survey-review-title" className="type-section" tabIndex={-1}>{t('surveys.review')}</h2>
        <AnswerReview questions={questions} answers={answers} />
        <ProductNote>{t('surveys.onceNote')}</ProductNote>
        <Button variant="secondary" disabled={busy} onClick={() => setReviewing(false)}>{t('surveys.editAnswers')}</Button>
        <Button type="submit" size="lg" disabled={disabled} data-testid="survey-confirm">{t('surveys.submit')}</Button>
      </form>
    )
  }
  return (
    <form data-testid="survey-form" className="flex flex-col gap-5" noValidate onSubmit={(event) => {
      event.preventDefault()
      if (!disabled) setReviewing(true)
    }}>
      {allowed && <FormDraftStatus dirty={draft.dirty && !savedDraft} storageError={draft.storageError} />}
      <ReadQuestions key={language} questions={questions} />

      {assistedPersonId && (
        <label className="flex min-h-12 items-center gap-3">
          <input type="checkbox" required className="size-5 shrink-0" checked={consented} onChange={(e) => setConsented(e.target.checked)} />
          {t('surveys.consent')}
        </label>
      )}

      {assistedPersonId && !consented && (
        <ol className="list-decimal space-y-3 pl-6" data-testid="assisted-read-through">
          {survey.questions.map(question => (
            <li key={question.id}>
              {localisedField(question, 'prompt', language)}
              {question.options.length > 0 && (
                <ul className="list-disc pl-5">
                  {question.options.map(option => <li key={option.value}>{localisedField(option, 'label', language)}</li>)}
                </ul>
              )}
            </li>
          ))}
        </ol>
      )}
      {allowed && (
        <fieldset disabled={busy} className="flex min-w-0 flex-col gap-5">
          {questions.map((question) => {
            const [value, setValue] = draft.field(question.id)
            return (
              <QuestionField
                key={question.id}
                question={question}
                onBusy={captureBusy}
                value={value ?? ''}
                onChange={(next) => {
                  setValue(next)
                  setSavedDraft(false)
                  setTooLarge(false)
                  if (question.id === refusedId || apiStatus(submit.error) === 413) submit.reset()
                }}
                language={language}
                error={question.id === refusedId ? refusal?.text : undefined}
              />
            )
          })}
        </fieldset>
      )}

      {allowed && draft.dirty && (
        <div className="flex flex-wrap items-center gap-2">
          <Button variant="secondary" disabled={draftDisabled} onClick={async () => {
            setSavingDraft(true)
            try { setSavedDraft(await draft.saveDraft()) } finally { setSavingDraft(false) }
          }}>{t('surveys.saveDraft')}</Button>
          <Button variant="danger" disabled={draftDisabled} onClick={() => setDiscarding(true)}>{t('surveys.deleteDraft')}</Button>
          {savedDraft && <p role="status">{t('surveys.savedDraft')}</p>}
        </div>
      )}
      {discarding && allowed && (
        <ConfirmDialog
          title={t('surveys.discardTitle')}
          detail={t('surveys.discardDetail')}
          confirmLabel={t('surveys.deleteDraft')}
          cancelLabel={t('surveys.editAnswers')}
          confirming={savingDraft}
          onCancel={() => setDiscarding(false)}
          onConfirm={async () => {
            setSavingDraft(true)
            try {
              await draft.discardDraft()
              setSavedDraft(false)
              setTooLarge(false)
              submit.reset()
            } finally {
              setSavingDraft(false)
              setDiscarding(false)
            }
          }}
        />
      )}
      <ProductNote>{t('surveys.onceNote')}</ProductNote>

      {tooLarge && <p className="order-last" role="alert">{t('surveys.photosTooLarge')}</p>}
      {refusal && !refusedId && (
        <div className="order-last" data-testid="survey-submit-error">
          <Notice variant="error" title={t('surveys.notSent')}>
            <p style={{ textWrap: 'pretty' }}>{refusal.text}</p>
          </Notice>
        </div>
      )}

      <Button
        type="submit"
        variant="primary"
        size="lg"
        data-testid="survey-submit"
        className="w-full font-semibold"
        disabled={disabled}
      >
        {submit.isPending || isSubmitting ? t('surveys.submitting') : t('surveys.review')}
      </Button>
    </form>
  )
}

/**
 * The database's refusal, as written — "question 3 is required", "this survey
 * is closed" — with its first letter raised, and the question it names. Machine
 * noise (a dropped connection, a constraint name) is replaced by
 * `humanizeDbError`; the refusal is not dressed as "something went wrong",
 * because nothing did: the database said no, and why.
 */
function refusalOf(error: Error, t: (key: string, values?: Record<string, string>) => string) {
  if (apiStatus(error) === 413) return { text: t('surveys.photosTooLarge'), position: undefined }
  const human = humanizeDbError(error)
  return human.kind === 'verbatim'
    ? { text: sentence(human.message), position: /^question (\d+)\b/.exec(human.message)?.[1] }
    : { text: t(human.key, human.values), position: human.values?.position }
}

interface FieldProps {
  question: SurveyQuestion
  value: string
  onChange: (value: string) => void
  onBusy?: (busy: boolean) => void
  language: string | undefined
  /** The database's refusal of this answer, shown under it. */
  error?: string
}

/**
 * One question. The position is shown because the database's refusals name
 * it ("question 3 is required"), and the farmer has to find question 3.
 */
export function QuestionField({ error, ...props }: FieldProps) {
  // Keep the exact space after a refusal clears, even if the translation wraps.
  const [previousError, setPreviousError] = useState(error)
  if (error && error !== previousError) setPreviousError(error)
  return (
    <div data-testid="survey-question" data-kind={props.question.kind} className="flex flex-col gap-2">
      <QuestionInput {...props} />
      {previousError && (
        <p
          role="alert"
          aria-hidden={!error}
          data-testid={error ? 'survey-question-error' : undefined}
          className="flex items-start gap-[7px] font-medium"
          style={{ visibility: error ? 'visible' : 'hidden', fontSize: 13, color: 'var(--flag-ink)', textWrap: 'pretty' }}
        >
          <BangMark />
          {previousError}
        </p>
      )}
    </div>
  )
}

function QuestionInput({ question, value, onChange, language, onBusy }: Omit<FieldProps, 'error'>) {
  const { t } = useTranslation()
  const inputId = `survey-q-${question.id}`
  const prompt = (
    <span className="flex flex-wrap items-baseline gap-x-2 gap-y-1">
      <span className="type-body-strong" style={{ color: 'var(--ink)', textWrap: 'pretty' }}>
        {`${question.position}. ${localisedField(question, 'prompt', language)}`}
      </span>
      <span className="type-note" style={{ color: question.required ? 'var(--ink-2)' : 'var(--ink-3)' }}>
        {question.required ? t('surveys.required') : t('surveys.optional')}
      </span>
    </span>
  )

  switch (question.kind) {
    case 'single_choice':
    case 'yes_no': {
      const options =
        question.kind === 'yes_no'
          ? [
              { value: 'yes', label: t('surveys.yes') },
              { value: 'no', label: t('surveys.no') },
            ]
          : question.options.map((option) => ({
              value: option.value,
              label: localisedField(option, 'label', language),
            }))
      return (
        <fieldset className="flex flex-col gap-2">
          <legend className="mb-2">{prompt}</legend>
          {options.map((option) => (
            <Choice
              key={option.value}
              type="radio"
              name={inputId}
              value={option.value}
              label={option.label}
              checked={value === option.value}
              onChange={() => onChange(option.value)}
            />
          ))}
        </fieldset>
      )
    }

    case 'multi_choice': {
      const chosen = readChoices(value)
      const toggle = (optionValue: string) => {
        const next = chosen.includes(optionValue)
          ? chosen.filter((v) => v !== optionValue)
          : [...chosen, optionValue]
        // Kept in the order the options are listed, whatever order they were ticked.
        onChange(writeChoices(question.options.map((o) => o.value).filter((v) => next.includes(v))))
      }
      return (
        <fieldset className="flex flex-col gap-2">
          <legend className="mb-2">{prompt}</legend>
          {question.options.map((option) => (
            <Choice
              key={option.value}
              type="checkbox"
              name={inputId}
              value={option.value}
              label={localisedField(option, 'label', language)}
              checked={chosen.includes(option.value)}
              onChange={() => toggle(option.value)}
            />
          ))}
        </fieldset>
      )
    }

    case 'photo':
    case 'location':
      return <SurveyCapture id={inputId} onBusy={onBusy} prompt={prompt} value={value} onChange={onChange} photo={question.kind === 'photo'} />

    case 'date':
      return (
        <div className="flex flex-col gap-2">
          <label htmlFor={inputId}>{prompt}</label>
          <input id={inputId} type="date" value={value} onChange={(e) => onChange(e.target.value)} style={{ ...CONTROL_FIELD, width: '100%' }} />
        </div>
      )

    case 'number':
      return (
        <div className="flex flex-col gap-2">
          <label htmlFor={inputId}>{prompt}</label>
          {/* Text with a decimal keypad, not type="number": the database parses
              the value and names the question when it cannot. */}
          <input
            id={inputId}
            type="text"
            inputMode="decimal"
            autoComplete="off"
            value={value}
            onChange={(event) => onChange(event.target.value)}
            style={{ ...CONTROL_FIELD, width: '100%', fontVariantNumeric: 'tabular-nums' }}
          />
        </div>
      )

    case 'text':
      return (
        <div className="flex flex-col gap-2">
          <label htmlFor={inputId}>{prompt}</label>
          <textarea
            id={inputId}
            rows={3}
            value={value}
            onChange={(event) => onChange(event.target.value)}
            style={{ ...CONTROL_FIELD, width: '100%' }}
          />
        </div>
      )
  }
}

/** A radio or checkbox row with a 48px target — tapped by a thumb, outdoors. */
function Choice({
  type,
  name,
  value,
  label,
  checked,
  onChange,
}: {
  type: 'radio' | 'checkbox'
  name: string
  value: string
  label: string
  checked: boolean
  onChange: () => void
}) {
  return (
    <label className="flex cursor-pointer items-center gap-3 px-3.5 py-2" style={choiceRow(checked)}>
      <input
        type={type}
        name={name}
        value={value}
        checked={checked}
        onChange={onChange}
        style={{ width: 20, height: 20, flex: 'none', accentColor: 'var(--primary)' }}
      />
      <span className="type-body" style={{ textWrap: 'pretty' }}>
        {label}
      </span>
    </label>
  )
}

function choiceRow(checked: boolean): CSSProperties {
  return {
    minHeight: 48,
    boxSizing: 'border-box',
    border: checked ? '1.5px solid var(--primary)' : '1.5px solid var(--rule-2)',
    borderRadius: 'var(--radius-control)',
    background: checked ? 'var(--primary-tint)' : 'var(--paper)',
    color: 'var(--ink)',
  }
}
