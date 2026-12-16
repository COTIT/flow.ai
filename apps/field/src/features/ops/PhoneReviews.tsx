import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { farmRecordsPhoneDecide, farmRecordsPhoneReviews } from '@sayla/api-client/endpoints/farm-records'

import { workspaceId } from '@/app/workspace'
import { Button } from '@/components/ui/button'
import { ErrorState } from '@/components/ErrorState'
import { formatTimestamp } from '@/lib/format'

export function PhoneReviews() {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  return (
    <details className="min-w-0 rounded-lg border border-rule bg-paper p-4"
      onToggle={event => setOpen(event.currentTarget.open)}>
      <summary className="min-h-12 cursor-pointer py-3 font-semibold">{t('register.reviews')}</summary>
      {open && <ReviewList />}
    </details>
  )
}

function ReviewList() {
  const { t } = useTranslation()
  const [page, setPage] = useState(1)
  const client = useQueryClient()
  const workspace = workspaceId()
  const key = ['phone-reviews', workspace]
  const list = useQuery({
    queryKey: [...key, page],
    queryFn: () => farmRecordsPhoneReviews(workspace, { page, page_size: 10 }),
  })
  const decide = useMutation({
    mutationFn: ({ id, approve, reason }: { id: string; approve: boolean; reason: string }) =>
      farmRecordsPhoneDecide(workspace, id, { approve, reason }),
    onSuccess: async () => { await client.invalidateQueries({ queryKey: key }) },
  })

  if (list.error) return <ErrorState error={list.error} onRetry={() => void list.refetch()} />
  if (!list.data) return <p role="status">{t('common.loading')}</p>
  return (
    <div className="flex flex-col gap-3">
      <p>{t('register.reviewPolicy')}</p>
      {list.data.data.length === 0 && <p role="status">{t('register.noShared')}</p>}
      {list.data.data.map(item => {
        const id = item.id
        const context = item.household + ' · ' + item.village + ' · ' + formatTimestamp(item.created_at)
        return (
          <section key={id ?? item.household_id + item.phone_suffix} aria-label={context}
            className="flex min-w-0 flex-col gap-2 border-t border-rule pt-3 wrap-anywhere">
            <h3 className="font-semibold">{context}</h3>
            <p>{t('register.phone')} · •••• {item.phone_suffix} · {t('register.reviewStatus.' + item.status)}</p>
            {item.reason && <p>{item.reason}</p>}
            {item.status === 'pending' && !item.can_review && <p>{t('register.conflict')}</p>}
            {id && item.can_review && <Decision id={id} pending={decide.isPending}
              send={(approve, reason) => decide.mutate({ id, approve, reason })} />}
            {id && decide.variables?.id === id && decide.error && <ErrorState error={decide.error} />}
          </section>
        )
      })}
      {decide.isSuccess && <p role="status">{t('register.reviewSaved')}</p>}
      <div className="flex flex-wrap gap-2">
        {page > 1 && <Button variant="secondary" disabled={decide.isPending} onClick={() => setPage(page - 1)}>{t('register.previousReviews')}</Button>}
        {page < list.data.meta.last_page && <Button variant="secondary" disabled={decide.isPending} onClick={() => setPage(page + 1)}>{t('register.nextReviews')}</Button>}
      </div>
    </div>
  )
}

function Decision({ id, pending, send }: { id: string; pending: boolean; send: (approve: boolean, reason: string) => void }) {
  const { t } = useTranslation()
  const [reason, setReason] = useState('')
  const disabled = pending || !reason.trim()
  return (
    <>
      <label htmlFor={id}>{t('register.decisionReason')}</label>
      <textarea className="w-full rounded-md border border-rule-2 p-2" id={id} required maxLength={500}
        value={reason} disabled={pending} onChange={e => setReason(e.target.value)} />
      <div className="flex flex-wrap gap-2">
        <Button disabled={disabled} onClick={() => send(true, reason.trim())}>{t('register.approve')}</Button>
        <Button variant="danger" disabled={disabled} onClick={() => send(false, reason.trim())}>{t('register.reject')}</Button>
      </div>
    </>
  )
}
