import { useRef, useState } from 'react'
import { getRouteApi, useBlocker, useNavigate } from '@tanstack/react-router'
import { Check, Circle, X } from 'lucide-react'
import { Notice } from '@sayla/ui/components/notice'
import { useTranslation } from 'react-i18next'

import { useSession } from '@/app/session'
import { ConfirmDialog } from '@/components/ConfirmDialog'
import { EmptyState } from '@/components/EmptyState'
import { ErrorState } from '@/components/ErrorState'
import { Loading } from '@/components/controls'
import { PageHeader } from '@/components/PageHeader'
import { StatusPill } from '@/components/StatusPill'
import { Button } from '@/components/ui/button'
import { CONTROL } from '@/components/controlStyles'
import { Field } from '@/features/ops/surveys/Field'
import { amountToMinor, invalidShillings, minorToAmount, UNKNOWN } from '@/features/ops/surveys/figures'
import { canAuthorSurveys } from '@/features/ops/surveys/permissions'
import { QuestionList, QuestionsEditor } from '@/features/ops/surveys/QuestionsEditor'
import { PageSaveContext, SurveyRevisionContext, usePageSaveRoot } from '@/features/ops/surveys/pageSave'
import { SurveyEditor } from '@/features/ops/surveys/SurveyEditor'
import { SurveyPreview } from '@/features/ops/surveys/SurveyPreview'
import { SurveyResults } from '@/features/ops/surveys/SurveyResults'
import { SurveyVouchers } from '@/features/ops/surveys/SurveyVouchers'
import { surveyDisplayStatus, timestampToDarDate } from '@/features/ops/surveys/surveyDates'
import {
  useSetSurveyStatus,
  useSurveyCorrections,
  useSetIncentiveCap,
  useSurveyAction,
  type SurveyAdminDetail,
  useSurveyAdminDetail,
  useUpdateSurvey,
  type Survey,
} from '@/features/ops/surveys/useSurveyAdmin'
import { formatMoney, formatPercent, formatPlainDate, formatTimestamp } from '@/lib/format'
import { localisedField } from '@/lib/names'

const route = getRouteApi('/_ops/ops/surveys/$surveyId')

type StatusChange = 'live' | 'closed'

/**
 * One survey, for ops and admin.
 *
 *   draft, admin      the editor, the questions, Publish
 *   draft, ops        the survey as written, read-only
 *   live or closed    results and vouchers; an admin may close a live one
 *
 * The status machine (draft -> live -> closed) and every precondition of
 * going live belong to the API. This screen offers the one legal next step to
 * an admin, behind a confirm dialog, and shows the API's sentence if it refuses.
 */
export function SurveyAdminDetailScreen() {
  const { surveyId } = route.useParams()
  const { t } = useTranslation()
  const query = useSurveyAdminDetail(surveyId)
  if (query.error) return <ErrorState error={query.error} onRetry={() => void query.refetch()} />
  if (query.isLoading) return <Loading testId="survey-detail-loading" />
  // Zero rows is an answer: this survey is not visible to this user.
  if (!query.data) return <EmptyState title={t('empty.noAccessToThis')} detail={t('empty.noAccessDetail')} />
  const { survey, questions } = query.data
  if (!Array.isArray(survey.publish_blockers) || !Number.isSafeInteger(survey.revision)
    || !Array.isArray(questions) || questions.some(q => !Array.isArray(q?.options))) {
    return <ErrorState error={new Error(t('surveys.incomplete'))} onRetry={() => void query.refetch()} />
  }

  return <SurveyVersion key={surveyId} detail={query.data} />
}

function SurveyVersion({ detail }: { detail: SurveyAdminDetail }) {
  const revision = useRef(detail.survey.revision)
  return (
    <SurveyRevisionContext.Provider value={revision}>
      <SurveyDetail {...detail} />
    </SurveyRevisionContext.Provider>
  )
}

function SurveyDetail({ survey, questions }: SurveyAdminDetail) {
  const surveyId = survey.id
  const navigate = useNavigate()
  const { t, i18n } = useTranslation()
  const action = useSurveyAction(survey)
  const cap = useSetIncentiveCap(survey)
  const [showRequests, setShowRequests] = useState(false)
  const [deleting, setDeleting] = useState(false)
  const { data: session } = useSession()
  const admin = canAuthorSurveys(session?.memberships)
  const update = useUpdateSurvey(surveyId)
  const setStatus = useSetSurveyStatus(surveyId)
  const [confirming, setConfirming] = useState<StatusChange | null>(null)
  const [previewing, setPreviewing] = useState(false)
  const page = usePageSaveRoot()
  const leaving = useBlocker({
    shouldBlockFn: () => page.unsaved,
    enableBeforeUnload: page.unsaved,
    withResolver: true,
  })

  const title = localisedField(survey, 'title', i18n.resolvedLanguage)
  const draft = survey.status === 'draft'
  const busy = setStatus.isPending || cap.isPending || action.isPending || page.saving
  const blocked = survey.publish_blockers.length > 0 || questions.length === 0 || page.unsaved || busy
  const next: StatusChange | null = !admin ? null : draft ? 'live' : survey.status === 'live' ? 'closed' : null

  const manage = (operation: 'copy' | 'delete') => {
    if (busy || page.unsaved) return
    action.mutate(operation, {
      onSuccess: (id) => void (id
        ? navigate({ to: '/ops/surveys/$surveyId', params: { surveyId: id } })
        : navigate({ to: '/ops/surveys', replace: true })),
      onSettled: () => setDeleting(false),
    })
  }

  const change = (status: StatusChange) => {
    if (busy || (status === 'live' && blocked)) return
    setStatus
      .mutateAsync(status)
      // The mutation's error state shows the guard's refusal.
      .catch(() => undefined)
      .finally(() => setConfirming(null))
  }

  return (
    <section className="flex w-full flex-col gap-5" data-testid="survey-admin-detail">
      <PageHeader
        title={
          <>
            {title} <StatusPill kind="survey" status={surveyDisplayStatus(survey)} />
          </>
        }
        backTo="/ops/surveys"
        backLabel={t('tour.back')}
        breadcrumbs={[{ label: t('surveyAdmin.title'), to: '/ops/surveys' }, { label: title }]}
        actions={
          next === 'live' ? (
            <div className="flex flex-wrap gap-2">
              <Button type="button" variant="secondary" data-testid="survey-preview-open" onClick={() => setPreviewing(true)}>
                {t('surveyAdmin.preview')}
              </Button>
              <Button
                type="button"
                data-testid="survey-publish"
                disabled={blocked}
                onClick={() => setConfirming('live')}
              >
                {t('surveyAdmin.publish')}
              </Button>
            </div>
          ) : next === 'closed' ? (
            <Button
              type="button"
              variant="secondary"
              data-testid="survey-close"
              disabled={busy}
              onClick={() => setConfirming('closed')}
            >
              {t('surveyAdmin.close')}
            </Button>
          ) : undefined
        }
      />

      <SurveyFacts survey={survey} />
      {admin && (
        <div className="flex flex-wrap gap-2">
          <Button variant="secondary" disabled={busy || page.unsaved} onClick={() => manage('copy')}>
            {t('surveyAdmin.copy')}
          </Button>
          {draft && (
            <Button variant="danger" disabled={busy || page.unsaved} onClick={() => setDeleting(true)}>
              {t('surveyAdmin.delete')}
            </Button>
          )}
        </div>
      )}
      {action.isError && <ErrorState error={action.error} />}
      {deleting && (
        <ConfirmDialog
          title={t('surveyAdmin.deleteTitle')}
          detail={t('surveyAdmin.deleteDetail', { title })}
          confirmLabel={t('surveyAdmin.delete')}
          cancelLabel={t('surveyAdmin.goBack')}
          confirming={action.isPending}
          onCancel={() => setDeleting(false)}
          onConfirm={() => manage('delete')}
        />
      )}

      {setStatus.isError && (
        <div data-testid="survey-status-error">
          <ErrorState error={setStatus.error} onRetry={() => setStatus.mutate(setStatus.variables!)} />
        </div>
      )}
      {setStatus.isSuccess && (
        <div data-testid="survey-status-done">
          <Notice variant="success" title={t(`surveyAdmin.statusDone.${setStatus.variables}`)} />
        </div>
      )}

      {draft && admin ? (
        <PageSaveContext.Provider value={page.context}>
          <PublishChecklist survey={survey} questions={questions.length} unsaved={page.unsaved} />
          <IncentiveLimit key={survey.incentive_cap_minor} survey={survey} cap={cap} disabled={busy || page.unsaved} />
          <fieldset className="flex min-w-0 flex-col gap-5" disabled={busy}>
            <SurveyEditor key={survey.updated_at} survey={survey} update={update} />
            <QuestionsEditor surveyId={survey.id} questions={questions} lockOrder={page.unsaved} />
          </fieldset>
          <SaveBar unsaved={page.unsaved} saving={page.saving} saved={page.saved} onSave={() => void page.saveAll()} />
        </PageSaveContext.Provider>
      ) : draft ? (
        <>
          <p className="type-body" style={{ color: 'var(--ink-2)' }}>
            {t('surveyAdmin.adminOnly')}
          </p>
          <QuestionList questions={questions} />
        </>
      ) : (
        <>
          <SurveyResults surveyId={survey.id} decimals={survey.reward.decimals} questions={questions} />
          <Button variant="secondary" className="w-fit" aria-expanded={showRequests} onClick={() => setShowRequests(!showRequests)}>
            {t('surveys.corrections')}
          </Button>
          {showRequests && <CorrectionRequests surveyId={survey.id} />}
          <SurveyVouchers surveyId={survey.id} />
        </>
      )}

      {previewing && <SurveyPreview survey={{ ...survey, questions }} onClose={() => setPreviewing(false)} />}

      {leaving.status === 'blocked' && (
        <ConfirmDialog
          title={t('surveyAdmin.leaveTitle')}
          detail={t('surveyAdmin.leaveDetail')}
          confirmLabel={t('surveyAdmin.leave')}
          cancelLabel={t('surveyAdmin.stay')}
          onCancel={() => leaving.reset()}
          onConfirm={() => leaving.proceed()}
        />
      )}

      {confirming && (
        <ConfirmDialog
          title={t(confirming === 'live' ? 'surveyAdmin.publishTitle' : 'surveyAdmin.closeTitle')}
          detail={t(confirming === 'live' ? 'surveyAdmin.publishDetail' : 'surveyAdmin.closeDetail')}
          confirmLabel={t(confirming === 'live' ? 'surveyAdmin.publish' : 'surveyAdmin.close')}
          cancelLabel={t('surveyAdmin.goBack')}
          confirming={setStatus.isPending}
          confirmDisabled={confirming === 'live' && blocked}
          onCancel={() => setConfirming(null)}
          onConfirm={() => change(confirming)}
        />
      )}
    </section>
  )
}

/** What the survey is, and who made it what it is. */
function SurveyFacts({ survey }: { survey: Survey }) {
  const { t, i18n } = useTranslation()
  const { minor, decimals, currency } = survey.reward

  return (
    <div className="flex flex-col gap-2.5">
      <dl className="grid gap-x-5 gap-y-1.5 sm:grid-cols-2 xl:grid-cols-4">
        <Fact label={t('surveyAdmin.columns.reward')} value={formatMoney(minor, decimals, currency, i18n.language)} testId="survey-fact-reward" />
        <Fact
          label={t('surveyAdmin.auditRate')}
          value={formatPercent(survey.audit_percent)}
          testId="survey-fact-audit"
        />
        {survey.closes_at && (
          <Fact
            label={t('surveyAdmin.closesOn')}
            value={formatPlainDate(timestampToDarDate(survey.closes_at))}
            testId="survey-fact-closes"
          />
        )}
        {survey.max_households != null && (
          <Fact label={t('surveyAdmin.maxHouseholds')} value={String(survey.max_households)} testId="survey-fact-max-households" />
        )}
        {survey.total_minor != null && survey.max_households != null && (
          <Fact
            label={t('surveyAdmin.total')}
            value={t('surveyAdmin.totalValue', {
              each: formatMoney(minor, decimals, currency, i18n.language),
              count: survey.max_households,
              total: formatMoney(survey.total_minor, decimals, currency, i18n.language),
            })}
            testId="survey-fact-total"
          />
        )}
      </dl>
      <p data-testid="survey-audit-help" className="type-note" style={{ color: 'var(--ink-2)', textWrap: 'pretty' }}>
        {t('surveyAdmin.auditHelp', { percent: survey.audit_percent })}
      </p>
      <p className="type-note flex flex-wrap gap-x-4 gap-y-1" style={{ color: 'var(--ink-2)' }}>
        <span data-testid="survey-created-by">{t('surveyAdmin.createdBy', { name: survey.created_by?.name ?? UNKNOWN })}</span>
        {survey.published_at && (
          <span data-testid="survey-published-by">
            {t('surveyAdmin.publishedBy', {
              date: formatTimestamp(survey.published_at),
              name: survey.published_by?.name ?? UNKNOWN,
            })}
          </span>
        )}
      </p>
    </div>
  )
}

function Fact({ label, value, testId }: { label: string; value: string; testId: string }) {
  return (
    <div className="flex min-w-0 flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
      <dt style={{ fontSize: 13, color: 'var(--ink-2)' }}>{label}</dt>
      <dd data-testid={testId} className="tabular min-w-0 font-semibold" style={{ fontSize: 15, overflowWrap: 'anywhere' }}>
        {value}
      </dd>
    </div>
  )
}

/** What publishing will send farmers, from the survey as stored (QA #24). */
function PublishChecklist({ survey, questions, unsaved }: { survey: Survey; questions: number; unsaved: boolean }) {
  const { t, i18n } = useTranslation()
  const { minor, decimals, currency } = survey.reward
  const issues = survey.publish_blockers
  const badQuestions = issues.filter((issue) => ['fewOptions', 'invalidOptions', 'invalidCondition'].includes(issue))
  const incentiveIssue = issues.find((issue) => issue === 'missingCap' || issue === 'overCap')
  const items: { key: string; state: 'ok' | 'todo' | 'note'; text: string }[] = [
    {
      key: 'questions',
      state: questions > 0 && !badQuestions.length ? 'ok' : 'todo',
      text: badQuestions.length
        ? badQuestions.map((issue) => t(`surveyAdmin.checklist.${issue}`)).join(' ')
        : questions > 0 ? t('surveyAdmin.checklist.questions', { count: questions }) : t('surveyAdmin.checklist.noQuestions'),
    },
    {
      key: 'incentive',
      state: incentiveIssue ? 'todo' : 'ok',
      text: incentiveIssue ? t(`surveyAdmin.checklist.${incentiveIssue}`) : t('surveyAdmin.checklist.incentive', { amount: formatMoney(minor, decimals, currency, i18n.language) }),
    },
    {
      key: 'closes',
      state: issues.includes('pastClosing') ? 'todo' : survey.closes_at ? 'ok' : 'note',
      text: issues.includes('pastClosing') ? t('surveyAdmin.checklist.pastClosing') : survey.closes_at
        ? t('surveyAdmin.checklist.closes', { date: formatPlainDate(timestampToDarDate(survey.closes_at)) })
        : t('surveyAdmin.checklist.noClose'),
    },
    ...(unsaved ? [{ key: 'unsaved', state: 'todo' as const, text: t('surveyAdmin.checklist.saveFirst') }] : []),
  ]
  const Icon = { ok: Check, todo: X, note: Circle }
  const colour = { ok: 'var(--green-ink)', todo: 'var(--flag-ink)', note: 'var(--ink-3)' }
  return (
    <section data-testid="publish-checklist" className="flex flex-col gap-1.5">
      <h2 className="type-section" style={{ color: 'var(--ink-3)' }}>
        {t('surveyAdmin.checklist.title')}
      </h2>
      <ul aria-live="polite" className="flex flex-col gap-1">
        {items.map(({ key, state, text }) => {
          const Mark = Icon[state]
          return (
            <li key={key} data-testid={`publish-check-${key}`} data-state={state} className="type-body flex items-start gap-2">
              <Mark aria-hidden size={16} strokeWidth={2.5} style={{ color: colour[state], flex: 'none', marginTop: 3 }} />
              <span style={{ textWrap: 'pretty' }}>{text}</span>
            </li>
          )
        })}
      </ul>
    </section>
  )
}

/** The page's one Save (QA #25). */
function SaveBar({ unsaved, saving, saved, onSave }: { unsaved: boolean; saving: boolean; saved: boolean; onSave: () => void }) {
  const { t } = useTranslation()
  return (
    <div
      data-testid="survey-save-bar"
      className="sticky bottom-0 z-10 flex flex-wrap items-center gap-3 py-3"
      style={{ background: 'var(--sand)', borderTop: '1px solid var(--rule)' }}
    >
      <Button type="button" data-testid="survey-save" disabled={!unsaved || saving} onClick={onSave}>
        {saving ? t('surveyAdmin.saving') : t('surveyAdmin.save')}
      </Button>
      <span role="status" className="type-note flex items-center gap-1.5" style={{ color: unsaved ? 'var(--ink-2)' : 'var(--green-ink)' }}>
        {unsaved ? (
          t('surveyAdmin.unsavedChanges')
        ) : saved ? (
          <span data-testid="survey-saved" className="flex items-center gap-1.5">
            <Check aria-hidden size={16} strokeWidth={2.5} />
            {t('surveyAdmin.saved')}
          </span>
        ) : null}
      </span>
    </div>
  )
}


function IncentiveLimit({ survey, cap, disabled }: { survey: Survey; cap: ReturnType<typeof useSetIncentiveCap>; disabled: boolean }) {
  const { t, i18n } = useTranslation()
  const { currency, decimals } = survey.reward
  const limit = survey.incentive_cap_minor
  const [amount, setAmount] = useState(limit == null ? '' : minorToAmount(limit, decimals))
  const minor = amountToMinor(amount, decimals)
  const invalid = invalidShillings(amount, currency, decimals) ? t('surveyAdmin.wholeShillings')
    : amount && (minor == null || minor < 1) ? t('surveyAdmin.invalidLimit') : undefined
  return (
    <details open={limit == null} className="min-w-0">
      <summary className="type-body-strong w-fit cursor-pointer py-3">
        {limit == null ? t('surveyAdmin.setLimit') : t('surveyAdmin.limitAmount', {
          amount: formatMoney(limit, decimals, currency, i18n.language),
        })}
      </summary>
      <form className="flex max-w-lg flex-col gap-2" onSubmit={(event) => {
        event.preventDefault()
        if (!disabled && !invalid && minor != null && minor > 0 && limit !== minor) cap.mutate(minor)
      }}>
        <Field label={t('surveyAdmin.limitField', { currency: currency.toUpperCase() })} htmlFor="survey-limit" error={invalid}>
          <input
            id="survey-limit"
            className="w-full"
            style={CONTROL}
            inputMode="decimal"
            disabled={disabled}
            aria-invalid={!!invalid}
            aria-describedby={invalid ? 'survey-limit-error survey-limit-help' : 'survey-limit-help'}
            value={amount}
            onChange={(event) => { cap.reset(); setAmount(event.target.value) }}
          />
        </Field>
        <p id="survey-limit-help" className="type-note">{t('surveyAdmin.limitHelp')}</p>
        <Button type="submit" className="w-fit" variant="secondary" disabled={disabled || !!invalid || minor == null || limit === minor}>
          {t('surveyAdmin.saveLimit')}
        </Button>
        {cap.isError && <ErrorState error={cap.error} />}
      </form>
    </details>
  )
}

function CorrectionRequests({ surveyId }: { surveyId: string }) {
  const { t } = useTranslation()
  const requests = useSurveyCorrections(surveyId)
  if (requests.isLoading) return <Loading testId="survey-corrections-loading" />
  if (requests.error) return <ErrorState error={requests.error} onRetry={() => void requests.refetch()} />
  if (!requests.data?.length) return <p role="status">{t('surveys.noCorrections')}</p>
  return (
    <ul className="flex flex-col gap-3" aria-label={t('surveys.corrections')}>
      {requests.data.map((row) => (
        <li key={row.response_id} className="min-w-0 wrap-anywhere">
          <h3 className="type-body-strong">{row.respondent_name} · {row.household_label}</h3>
          <p className="type-note">{t('surveys.requestedOn', { date: formatTimestamp(row.requested_at) })}</p>
          <p>{row.reason}</p>
        </li>
      ))}
    </ul>
  )
}
