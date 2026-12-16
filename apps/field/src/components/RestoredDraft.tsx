import { useTranslation } from 'react-i18next'

import { Button } from '@/components/ui/button'
import { formatTimestamp } from '@/lib/format'

export function RestoredDraft({ savedAt, onContinue, onDiscard }: {
  savedAt: number | null
  onContinue: () => void
  onDiscard: () => Promise<void>
}) {
  const { t } = useTranslation()
  return (
    <div className="flex flex-wrap items-center gap-3 rounded-lg border border-rule bg-paper p-3">
      <p role="status">{savedAt ? t('offline.restored', { date: formatTimestamp(new Date(savedAt).toISOString()) }) : t('offline.olderDraft')}</p>
      <Button type="button" onClick={onContinue}>{t('offline.continueDraft')}</Button>
      <Button type="button" variant="secondary" onClick={() => {
        if (window.confirm(t('offline.discardDraft'))) void onDiscard()
      }}>{t('offline.startAgain')}</Button>
    </div>
  )
}
