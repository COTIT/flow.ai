import { useState } from 'react'
import { getRouteApi, useBlocker } from '@tanstack/react-router'
import { Check, Circle, X } from 'lucide-react'
import { Notice } from '@verzo/ui/components/notice'
import { useTranslation } from 'react-i18next'
import { formatMoney } from '@verzo/ui/lib/money'

import { useSession } from '@/app/session'
import { ConfirmDialog } from '@/components/ConfirmDialog'
import { EmptyState } from '@/components/EmptyState'
import { ErrorState } from '@/components/ErrorState'
import { Loading } from '@/components/controls'
import { PageHeader } from '@/components/PageHeader'
import { StatusPill } from '@/components/StatusPill'
import { Button } from '@/components/ui/button'
import { UNKNOWN } from '@/features/ops/surveys/figures'
import { canAuthorSurveys } from '@/features/ops/surveys/permissions'
import { QuestionList, QuestionsEditor } from '@/features/ops/surveys/QuestionsEditor'
import { PageSaveContext, usePageSaveRoot } from '@/features/ops/surveys/pageSave'
import { SurveyEditor } from '@/features/ops/surveys/SurveyEditor'
import { SurveyPreview } from '@/features/ops/surveys/SurveyPreview'
import { SurveyResults } from '@/features/ops/surveys/SurveyResults'
import { SurveyVouchers } from '@/features/ops/surveys/SurveyVouchers'
import { timestampToDarDate } from '@/features/ops/surveys/surveyDates'
import {
  useSetSurveyStatus,
  useSurveyAdminDetail,
  useUpdateSurvey,
  type Survey,
} from '@/features/ops/surveys/useSurveyAdmin'
import { formatPercent, formatPlainDate, formatTimestamp } from '@/lib/format'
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
  const { t, i18n } = useTranslation()
  const query = useSurveyAdminDetail(surveyId)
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

  if (query.error) return <ErrorState error={query.error} onRetry={() => void query.refetch()} />
  if (query.isLoading) return <Loading testId="survey-detail-loading" />
  // Zero rows is an answer: this survey is not visible to this user.
  if (!query.data) return <EmptyState title={t('empty.noAccessToThis')} detail={t('empty.noAccessDetail')} />

  const { survey, questions } = query.data
  const title = localisedField(survey, 'title', i18n.resolvedLanguage)
  const draft = survey.status === 'draft'
  const next: StatusChange | null = !admin ? null : draft ? 'live' : survey.status === 'live' ? 'closed' : null

  const change = (status: StatusChange) => {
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
            {title} <StatusPill kind="survey" status={survey.status} />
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
                // Facts, not the API's rules: it still checks every question when asked.
                disabled={setStatus.isPending || questions.length === 0 || page.unsaved}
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
              disabled={setStatus.isPending}
              onClick={() => setConfirming('closed')}
            >
              {t('surveyAdmin.close')}
            </Button>
          ) : undefined
        }
      />

      <SurveyFacts survey={survey} />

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
          {/* Keyed by the stored version: a confirmed save comes back with a
              new updated_at, and the form starts again from what was saved. */}
          <SurveyEditor key={survey.updated_at} survey={survey} update={update} />
          <QuestionsEditor surveyId={survey.id} questions={questions} />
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
    <div className="grid items-baseline gap-3" style={{ gridTemplateColumns: 'minmax(0, 1fr) auto' }}>
      <dt style={{ fontSize: 13, color: 'var(--ink-2)' }}>{label}</dt>
      <dd data-testid={testId} className="tabular font-semibold" style={{ fontSize: 15 }}>
        {value}
      </dd>
    </div>
  )
}

/** What publishing will send farmers, from the survey as stored (QA #24). */
function PublishChecklist({ survey, questions, unsaved }: { survey: Survey; questions: number; unsaved: boolean }) {
  const { t, i18n } = useTranslation()
  const { minor, decimals, currency } = survey.reward
  const items: { key: string; state: 'ok' | 'todo' | 'note'; text: string }[] = [
    {
      key: 'questions',
      state: questions > 0 ? 'ok' : 'todo',
      text: questions > 0 ? t('surveyAdmin.checklist.questions', { count: questions }) : t('surveyAdmin.checklist.noQuestions'),
    },
    {
      key: 'incentive',
      state: 'ok',
      text: t('surveyAdmin.checklist.incentive', { amount: formatMoney(minor, decimals, currency, i18n.language) }),
    },
    {
      key: 'closes',
      state: survey.closes_at ? 'ok' : 'note',
      text: survey.closes_at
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
      <ul className="flex flex-col gap-1">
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
