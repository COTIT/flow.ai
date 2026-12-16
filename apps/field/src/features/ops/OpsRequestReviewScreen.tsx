import { useState } from 'react'
import { getRouteApi } from '@tanstack/react-router'
import { Notice } from '@sayla/ui/components/notice'
import { useTranslation } from 'react-i18next'

import { ConfirmDialog } from '@/components/ConfirmDialog'
import { EmptyState } from '@/components/EmptyState'
import { ErrorState } from '@/components/ErrorState'
import { BUTTON_PRIMARY, CONTROL } from '@/components/controlStyles'
import { Loading } from '@/components/controls'
import { BangMark } from '@/components/marks'
import { PageHeader } from '@/components/PageHeader'
import { StatusPill } from '@/components/StatusPill'
import { AcquisitionPill } from '@/components/OfferedPills'
import { ProvenanceBadge } from '@/components/ProvenanceBadge'
import {
  requiresDecisionNote,
  reviewerActions,
  type ReviewerAction,
} from '@/features/ops/transitions'
import { useOpsRequest, useReviewAction, useVillageEnergy } from '@/features/ops/useOpsRequests'
import { humanizeDbError } from '@/lib/errors'
import { formatKw, formatKwh, formatTimestamp } from '@/lib/format'

const route = getRouteApi('/_ops/ops/requests/$requestId')

/**
 * Spec 7.3 — the review screen.
 *
 * Offers the transitions the status suggests; the API decides what is allowed
 * and its refusal is shown as written.
 */
export function OpsRequestReviewScreen() {
  const { requestId } = route.useParams()
  const { t } = useTranslation()
  const query = useOpsRequest(requestId)
  const energy = useVillageEnergy(query.request?.village_id)
  const review = useReviewAction(requestId, query.request?.village_id)

  const [note, setNote] = useState('')
  const [missingNote, setMissingNote] = useState(false)
  // Approve and reject cannot be undone, so they wait here until the reviewer confirms.
  const [confirming, setConfirming] = useState<'approve' | 'reject' | null>(null)

  if (query.error) return <ErrorState error={query.error} onRetry={() => void query.refetch()} />

  if (query.isLoading) {
    return (
      <Loading testId="ops-review-loading" />
    )
  }

  // Not found is an answer: someone else's request, or none.
  if (!query.request) {
    return <EmptyState title={t('ops.notFoundTitle')} detail={t('ops.notFoundDetail')} />
  }

  const request = query.request
  const estimate = request.estimate
  const actions = reviewerActions(request.status)

  // The API decides whether a note is needed; its refusal of the note is shown at the field.
  const noteRefused = review.isError
    ? (review.error as { response?: { data?: { errors?: { note?: string[] } } } } | null)?.response?.data?.errors?.note?.[0]
    : undefined
  const noteError = missingNote && !note.trim() ? t('ops.noteRequired') : noteRefused ? humanize(noteRefused, t) : null

  const run = (action: ReviewerAction) => {
    if (action === 'approve' || action === 'reject') {
      if (!note.trim()) {
        setMissingNote(true)
        document.getElementById('decision-note')?.focus()
        return
      }
      setConfirming(action)
      return
    }
    submit(action)
  }

  const submit = (action: ReviewerAction) =>
    review.mutate({ action, note: note.trim() || undefined })

  return (
    <section className="flex w-full flex-col gap-[18px]" data-testid="request-review">
      <PageHeader
        title={<>{request.equipment_name} <StatusPill kind="request" status={request.status} /> <AcquisitionPill mode={request.acquisition} /></>}
        backTo="/ops/requests"
        backLabel={t('tour.back')}
        breadcrumbs={[{ label: t('nav.requests'), to: '/ops/requests' }, { label: request.equipment_name }]}
      />
      <header className="flex flex-col gap-2.5">
        <ProvenanceBadge source={request.source} verification={request.verification} confidence={request.confidence} capturedAt={request.captured_at} capturedBy={request.captured_by_name} />
        <dl className="grid gap-x-5 gap-y-1.5 sm:grid-cols-2">
          <Row label={t('ops.applicant')} value={request.applicant} />
          <Row label={t('ops.village')} value={request.village_name} />
          <Row label={t('ops.farm')} value={request.farm_label ?? '—'} />
          {request.submitted_at && (
            <Row label={t('ops.colSubmitted')} value={formatTimestamp(request.submitted_at)} />
          )}
        </dl>
        {request.purpose && (
          <p style={{ fontSize: 15, lineHeight: 1.55, color: 'var(--ink-2)' }}>{request.purpose}</p>
        )}
      </header>

      {/*
        The inputs the estimate was calculated from, as they were at the moment
        it was stored. A snapshot of an estimate, so neither half is a
        measurement; the wording below says so.
      */}
      <section
        className="flex flex-col gap-2 p-4"
        data-testid="review-estimate"
        style={{
          border: '1px solid var(--rule-2)',
          borderRadius: 'var(--radius-card)',
          background: 'var(--paper)',
        }}
      >
        <h2 className="type-section" style={{ color: 'var(--ink-3)' }}>
          {t('ops.snapshotted')}
        </h2>
        <p className="type-note" style={{ color: 'var(--ink-2)', textWrap: 'pretty' }}>
          {t('ops.snapshottedNote')}
        </p>
        {estimate ? (
          <dl className="grid gap-x-5 gap-y-1.5 sm:grid-cols-2">
            <Row label={t('estimate.ratedPower')} value={formatKw(estimate.rated_power_kw)} />
            <Row label={t('estimate.quantity')} value={String(estimate.quantity)} />
            <Row label={t('estimate.hours')} value={String(estimate.hours_per_day)} />
            <Row label={t('estimate.days')} value={String(estimate.days_per_week)} />
            <Row label={t('estimate.peak')} value={formatKw(estimate.est_power_kw)} />
            <Row label={t('estimate.perWeek')} value={formatKwh(estimate.est_kwh_per_week)} />
          </dl>
        ) : (
          <Notice variant="info" title={t('requests.noEstimate')}>{t('requests.noEstimateDetail')}</Notice>
        )}
        <p style={{ fontSize: 13, lineHeight: 1.5, fontWeight: 500 }}>{t('estimate.isEstimate')}</p>
      </section>

      <section className="flex flex-col gap-2.5">
        <h2 className="type-section" style={{ color: 'var(--ink-3)' }}>
          {t('ops.headroom')}
        </h2>
        {energy.isLoading ? (
          <Loading />
        ) : energy.error ? (
          <ErrorState error={energy.error} onRetry={() => void energy.refetch()} />
        ) : energy.data ? (
          <>
            <div className="flex flex-wrap gap-2.5">
              <Cell
                label={t('ops.capacity')}
                value={formatKw(energy.data.capacity_kw)}
                /* Capacity is PLANNED, never measured. The basis is in the
                   cell, not in a row of its own. */
                pill={energy.data.capacity_basis ? t(`capacityBasis.${energy.data.capacity_basis}`) : undefined}
              />
              <Cell
                label={t('ops.headroom')}
                value={formatKw(energy.data.headroom_kw)}
                testId="review-headroom"
              />
            </div>

            {/* Two cells with a rule between them: no layout here sums them. */}
            <div
              data-testid="review-peaks"
              className="flex flex-wrap items-stretch overflow-hidden"
              style={{ border: '1px solid var(--rule-2)', borderRadius: 'var(--radius-card)' }}
            >
              <Peak
                label={t('ops.prospectivePeak')}
                value={formatKw(energy.data.prospective_peak_kw)}
              />
              <span
                aria-hidden
                style={{ flex: '0 0 auto', width: '100%', height: 1, background: 'var(--rule-2)' }}
              />
              <Peak
                label={t('ops.approvedPeak')}
                value={formatKw(energy.data.approved_peak_kw)}
                testId="review-approved-peak"
                decided
              />
            </div>

            <dl className="grid gap-x-5 gap-y-1.5 sm:grid-cols-2">
              <Row
                label={t('ops.simultaneity')}
                value={String(energy.data.simultaneity_factor ?? '—')}
              />
            </dl>
          </>
        ) : (
          <Notice variant="info" title={t('ops.noHeadroom')}>{t('ops.noHeadroomDetail')}</Notice>
        )}
        {/* Prospective and approved are separate figures, never summed. */}
        <p style={{ fontSize: 13, lineHeight: 1.5, fontWeight: 500, textWrap: 'pretty' }}>
          {t('ops.neverSummed')}
        </p>
      </section>

      {request.decision_note && (
        <section className="flex flex-col gap-1.5">
          <h2 className="type-section" style={{ color: 'var(--ink-3)' }}>
            {t('requests.decision')}
          </h2>
          <p style={{ fontSize: 15, lineHeight: 1.55 }}>{request.decision_note}</p>
          {request.decided_at && (
            <p className="type-note" style={{ color: 'var(--ink-3)' }}>
              {formatTimestamp(request.decided_at)}
            </p>
          )}
        </section>
      )}

      {review.isError && !noteError && (
        <div data-testid="review-error">
          <ErrorState error={review.error} onRetry={() => review.mutate(review.variables!)} />
        </div>
      )}
      {review.isSuccess && (
        <div data-testid="review-done">
          <Notice variant="success" title={t(`ops.reviewDone.${review.variables.action}`)} />
        </div>
      )}

      {actions.length === 0 ? (
        <p style={{ fontSize: 15, color: 'var(--ink-2)' }}>{t('ops.noActions')}</p>
      ) : (
        <section data-testid="review-decision" className="flex flex-col gap-3">
          {actions.some(requiresDecisionNote) && (
            <div className="flex flex-col gap-1.5">
              <label
                className="block"
                htmlFor="decision-note"
                style={{ fontSize: 13, fontWeight: 600, color: 'var(--ink-2)' }}
              >
                {t('ops.decisionNote')}
              </label>
              <textarea
                id="decision-note"
                data-testid="decision-note"
                rows={2}
                value={note}
                onChange={(e) => setNote(e.target.value)}
                aria-invalid={noteError ? true : undefined}
                aria-describedby={noteError ? 'decision-note-error' : undefined}
                className="w-full"
                style={
                  noteError ? { ...CONTROL, border: '1.5px solid var(--flag-ink)' } : CONTROL
                }
              />
              {noteError && (
                <p
                  id="decision-note-error"
                  data-testid="decision-note-error"
                  role="alert"
                  className="flex items-start gap-[7px] font-medium"
                  style={{ fontSize: 13, color: 'var(--flag-ink)' }}
                >
                  <BangMark />
                  {noteError}
                </p>
              )}
            </div>
          )}

          <div className="flex flex-wrap gap-2">
            {actions.map((action) => (
              <button
                key={action}
                type="button"
                data-testid={`action-${action}`}
                disabled={review.isPending}
                onClick={() => run(action)}
                className="disabled:opacity-60"
                style={action === 'reject' ? { ...BUTTON_PRIMARY, color: 'var(--flag-ink)', background: 'var(--paper)', border: '1px solid currentColor' } : BUTTON_PRIMARY}
              >
                {review.isPending ? t('ops.working') : t(`ops.${camel(action)}`)}
              </button>
            ))}
          </div>
        </section>
      )}

      {confirming && (
        <ConfirmDialog
          title={t(confirming === 'approve' ? 'ops.confirmApproveTitle' : 'ops.confirmRejectTitle')}
          detail={t(confirming === 'approve' ? 'ops.confirmApproveDetail' : 'ops.confirmRejectDetail')}
          confirmLabel={t(`ops.${confirming}`)}
          cancelLabel={t('ops.confirmCancel')}
          confirming={review.isPending}
          onConfirm={() => {
            submit(confirming)
            setConfirming(null)
          }}
          onCancel={() => setConfirming(null)}
        />
      )}
    </section>
  )
}

/** A message from the API, as written (or its known translation). */
function humanize(text: string, t: (key: string, values?: Record<string, unknown>) => string): string {
  const human = humanizeDbError(text)
  return human.kind === 'verbatim' ? human.message : t(human.key, human.values)
}

function camel(action: ReviewerAction): string {
  return action === 'start_review' ? 'startReview' : action
}

function Row({ label, value, testId }: { label: string; value: string; testId?: string }) {
  return (
    <div
      className="grid items-baseline gap-3"
      style={{ gridTemplateColumns: 'minmax(0, 1fr) auto' }}
    >
      <dt style={{ fontSize: 13, color: 'var(--ink-2)' }}>{label}</dt>
      <dd data-testid={testId} className="tabular font-semibold" style={{ fontSize: 15 }}>
        {value}
      </dd>
    </div>
  )
}

/** A figure in a cell of its own, with anything that qualifies it inside. */
function Cell({
  label,
  value,
  testId,
  pill,
}: {
  label: string
  value: string
  testId?: string
  pill?: string
}) {
  return (
    <div
      className="flex min-w-0 flex-col gap-1 px-3.5 py-3"
      style={{
        flex: '1 1 180px',
        border: '1px solid var(--rule)',
        borderRadius: 'var(--radius-control)',
        background: 'var(--sand-2)',
      }}
    >
      <span className="type-note" style={{ color: 'var(--ink-2)' }}>
        {label}
      </span>
      <span className="flex flex-wrap items-baseline gap-2">
        <span data-testid={testId} className="tabular type-figure">
          {value}
        </span>
        {pill && (
          <span
            data-testid="review-capacity-basis"
            className="type-column-label px-2 py-[3px]"
            style={{
              border: '1px solid var(--rule-2)',
              borderRadius: 'var(--radius-pill)',
              background: 'var(--paper)',
              color: 'var(--ink-2)',
              fontWeight: 700,
            }}
          >
            {pill}
          </span>
        )}
      </span>
    </div>
  )
}

/** One of the two peaks the review must never let be read as a sum. */
function Peak({
  label,
  value,
  testId,
  decided = false,
}: {
  label: string
  value: string
  testId?: string
  decided?: boolean
}) {
  return (
    <div
      data-peak-cell={decided ? 'approved' : 'prospective'}
      className="flex flex-col gap-0.5 p-3.5"
      style={{
        flex: '1 1 160px',
        minWidth: 0,
        background: decided ? 'var(--primary-tint)' : 'var(--paper)',
      }}
    >
      <span className="type-note" style={{ color: decided ? 'var(--primary-ink)' : 'var(--ink-3)' }}>
        {label}
      </span>
      <span
        data-testid={testId}
        className="tabular type-figure"
        style={decided ? { color: 'var(--primary-ink)' } : undefined}
      >
        {value}
      </span>
    </div>
  )
}
