import { Notice } from '@verzo/ui/components/notice'
import { useTranslation } from 'react-i18next'

import { UnsavedDraftBadge } from '@/components/UnsavedDraftBadge'

/**
 * The row is always there (min-h-7), so the badge appearing on the first
 * keystroke does not push the fields and the button down (QA #12).
 * `errorCount` is how many fields show an error right now.
 */
export function FormDraftStatus({ dirty, storageError, errorCount = 0 }: { dirty: boolean; storageError: boolean; errorCount?: number }) {
  const { t } = useTranslation()
  return (
    <div data-testid="form-draft-status" className="flex min-h-7 flex-col items-start gap-2">
      {errorCount > 0 ? <UnsavedDraftBadge errors={errorCount} /> : dirty && <UnsavedDraftBadge />}
      {storageError && (
        <div data-testid="draft-storage-error" className="w-full">
          <Notice variant="warning" title={t('draft.storageError')} />
        </div>
      )}
    </div>
  )
}
