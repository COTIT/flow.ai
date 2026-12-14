import { useCallback, useEffect, useRef, useState } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { useFieldUpdate } from '@/lib/useFieldUpdate'

import { Button } from '@/components/ui/button'
import { restoreOutbox, syncOutbox } from '@/lib/outbox'
import { offlineScope } from '@/lib/offlineStorage'
import { useOnline } from '@/lib/useOnline'
import { useOutbox, useQueuedForm } from '@/lib/useQueuedForm'

export function QueuedForm({ clientRef }: { clientRef: string }) {
  const { t } = useTranslation()
  const item = useQueuedForm(clientRef)
  return <p role="status" className="type-body-strong">{t(item?.status === 'sent' ? 'offline.sent' : item?.status === 'documents' ? 'offline.documents' : 'offline.queued')}</p>
}

export function OfflineStatus({ userId }: { userId?: string }) {
  const { t, i18n } = useTranslation()
  const { waiting: update, later, reload } = useFieldUpdate()
  const client = useQueryClient()
  const online = useOnline()
  const items = useOutbox()
  const pending = items.filter(s => s.status !== 'sent')
  const running = useRef(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState(false)
  const scope = offlineScope()
  const owner = scope?.userId === userId ? scope?.owner : undefined
  const run = useCallback(async (manual = false, restore = false) => {
    const current = offlineScope()
    if (!current || current.owner !== owner || running.current) return
    running.current = true
    setBusy(true)
    setError(false)
    try {
      if (restore) await restoreOutbox(current)
      if (await syncOutbox(current, manual)) await client.invalidateQueries()
    } catch {
      setError(true)
    } finally {
      setBusy(false)
      running.current = false
    }
  }, [client, owner])

  useEffect(() => {
    const start = window.setTimeout(() => void run(false, true), 0)
    const retry = () => { void run() }
    window.addEventListener('online', retry)
    const timer = window.setInterval(retry, 60_000)
    return () => {
      window.clearTimeout(start)
      window.removeEventListener('online', retry)
      window.clearInterval(timer)
    }
  }, [run])

  if (!update && online && !error && !pending.length && !items.length) return null
  return (
    <aside className="flex flex-col gap-2 border-b border-rule bg-paper px-4 py-2 text-sm">
      {update && (
        <div className="flex flex-wrap items-center gap-2">
          <span role="status">{t('offline.update')}</span>
          <Button className="min-h-11" disabled={!online || busy} onClick={reload}>{t('offline.reload')}</Button>
          <Button className="min-h-11" variant="secondary" onClick={later}>{t('offline.later')}</Button>
        </div>
      )}
      <div role="status" className="flex flex-col gap-1">
        {!online && <p>{t('offline.disconnected')}</p>}
        {error && <p>{t('offline.syncError')}</p>}
        {pending.length > 0 && <p>{t(busy ? 'offline.sending' : 'offline.waiting', { count: pending.length })}</p>}
        {items.length > pending.length && <p>{t('offline.sent')}</p>}
      </div>
      {pending.length > 0 && (
        <ul className="flex max-h-40 flex-col overflow-auto">
          {pending.map(item => (
            <li key={item.ref}>
              <a className="inline-flex min-h-11 items-center text-primary-ink underline" href={item.href}>
                {t('offline.' + item.kind)} · {new Date(item.created).toLocaleString(i18n.resolvedLanguage)} · {t('offline.' + item.status)}
              </a>
            </li>
          ))}
        </ul>
      )}
      {(error || pending.length > 0) && <Button className="min-h-11 self-start" variant="secondary" disabled={!online || busy} onClick={() => void run(true, error)}>{t('offline.retry')}</Button>}
    </aside>
  )
}
