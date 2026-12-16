import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { farmRecordsPrivacy, farmRecordsPrivacyChoose, farmRecordsPrivacyPublish } from '@sayla/api-client/endpoints/farm-records'
import type { PrivacyChoice, PrivacySettings, PublishPrivacyNotice } from '@sayla/api-client/model'
import type { AppSession } from './session'
import { workspaceId } from './workspace'
import { ErrorState } from '@/components/ErrorState'
import { Loading } from '@/components/controls'
import { BUTTON_PRIMARY, BUTTON_SECONDARY, CONTROL } from '@/components/controlStyles'

export function PrivacyDialog({ session, close }: {session: AppSession; close: () => void}) {
  const ref = useRef<HTMLDialogElement>(null)
  const { t } = useTranslation()
  const client = useQueryClient()
  const ws = workspaceId()
  const key = ['privacy', ws, session.userId]
  const admin = session.memberships.some(m => m.project_id === ws && m.role === 'admin' && !m.revoked_at)
  const query = useQuery({ queryKey: key, queryFn: async () => (await farmRecordsPrivacy(ws)).data })
  const save = useMutation({
    mutationFn: async (body: PrivacyChoice | PublishPrivacyNotice) =>
      'accepted' in body ? (await farmRecordsPrivacyChoose(ws, body)).data : (await farmRecordsPrivacyPublish(ws, body)).data,
    onSuccess: data => client.setQueryData(key, data),
  })
  useEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    return () => dialog.close()
  }, [])
  return <dialog ref={ref} aria-labelledby="privacy-heading" onCancel={e => {
    e.preventDefault()
    if (!save.isPending) close()
  }} className="m-auto max-h-[90dvh] w-[min(36rem,94vw)] overflow-auto rounded-xl bg-paper p-5 text-ink backdrop:bg-[var(--scrim)]">
    <div className="flex items-center justify-between gap-3">
      <h2 className="type-section" id="privacy-heading">{t('extra.privacy')}</h2>
      <button style={BUTTON_SECONDARY} disabled={save.isPending} onClick={close}>{t('common.close')}</button>
    </div>
    {query.error ? <ErrorState error={query.error} onRetry={() => void query.refetch()} /> : !query.data ? <Loading /> :
      <PrivacyForm key={query.data.revision} data={query.data} admin={admin} pending={save.isPending}
        onChange={save.reset} submit={save.mutate} />}
    {save.isSuccess && <p role="status">{t('extra.saved')}</p>}
    {save.error && <ErrorState error={save.error} onRetry={() => { save.reset(); void query.refetch() }} />}
  </dialog>
}

function PrivacyForm({data, admin, pending, submit, onChange}: {
  data: PrivacySettings; admin: boolean; pending: boolean
  submit: (body: PrivacyChoice | PublishPrivacyNotice) => void; onChange: () => void
}) {
  const { t, i18n } = useTranslation()
  const sw = i18n.resolvedLanguage?.startsWith('sw')
  const [accepted, setAccepted] = useState(data.accepted)
  const [sms, setSms] = useState(data.sms)
  return <fieldset disabled={pending} className="mt-4 grid min-w-0 gap-4" onChange={onChange}>
    {!data.revision ? <p>{t('extra.unpublished')}</p> :
      <form className="grid gap-3" onSubmit={e => {
        e.preventDefault()
        if (!pending) submit({ revision: data.revision, accepted, sms: accepted && sms })
      }}>
        <p className="whitespace-pre-wrap wrap-anywhere">{sw ? data.text_sw : data.text_en}</p>
        <label className="min-h-11"><input type="checkbox" checked={accepted}
          onChange={e => {setAccepted(e.target.checked); if (!e.target.checked) setSms(false)}} /> {t('extra.accept', { revision: data.revision })}</label>
        {(data.sms_available || data.sms) && <>
          <label className="min-h-11"><input type="checkbox" disabled={!accepted} checked={sms}
            onChange={e => setSms(e.target.checked)} /> {t('extra.sms')}</label>
          <p className="wrap-anywhere">{sw ? data.reminder_sw : data.reminder_en}</p>
        </>}
        <button style={BUTTON_PRIMARY} disabled={accepted === data.accepted && sms === data.sms}>{t('extra.saveChoice')}</button>
      </form>}
    {admin && <details>
      <summary className="min-h-11 cursor-pointer">{t('extra.publishNotice')}</summary>
      <form className="grid gap-3" onSubmit={e => {
        e.preventDefault()
        const values = new FormData(e.currentTarget)
        const field = (key: string) => String(values.get(key) ?? '').trim()
        if (!pending && window.confirm(t('extra.publishWarning'))) submit({
          expected_revision: data.revision, text_en: field('text_en'), text_sw: field('text_sw'),
          reminder_en: field('reminder_en') || null, reminder_sw: field('reminder_sw') || null,
        })
      }}>
        <p>{t('extra.policyHint')}</p>
        {(['text_en','text_sw','reminder_en','reminder_sw'] as const).map(k =>
          <label key={k}>{t('extra.' + k)}
            <textarea name={k} rows={k.startsWith('text') ? 5 : 2} style={CONTROL} className="w-full"
              required={k.startsWith('text')} maxLength={k.startsWith('text') ? 10000 : 320} defaultValue={data[k] ?? ''} />
          </label>)}
        <button style={BUTTON_PRIMARY}>{t('extra.publishNotice')}</button>
      </form>
    </details>}
  </fieldset>
}
