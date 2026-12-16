import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { ConfirmDialog } from '@/components/ConfirmDialog'
import { ErrorState } from '@/components/ErrorState'
import { Button } from '@/components/ui/button'
import type { EquipmentItem } from '@/features/farmer/useEquipment'
import type { LoanItem } from '@/features/farmer/useResources'
import type { ResourceKind } from '@/features/farmer/resourceKind'
import { formatTimestamp, UNKNOWN } from '@/lib/format'
import { CatalogueCreatePanel } from './CatalogueCreatePanel'
import { useListingHistory, useListingStatus } from './useCatalogue'

export type Listing = EquipmentItem | LoanItem

const fields: Record<string, string> = {
  code: 'code', category_id: 'colCategory', name_en: 'nameEn', name_sw: 'nameSw',
  description_en: 'descriptionEn', description_sw: 'descriptionSw',
  rated_power_kw: 'colPower', typical_hours_per_day: 'colHours', typical_days_per_week: 'colDays',
  can_rent: 'colOffered', can_buy: 'colOffered', indicative_price_minor: 'colPrice',
  indicative_rent_per_day_minor: 'colRent', indicative_min_minor: 'colRange', indicative_max_minor: 'colRange',
}

export function CatalogueManagePanel({ listing, onClose }: { listing: Listing; onClose: () => void }) {
  const { t } = useTranslation()
  const kind: ResourceKind = 'category' in listing ? 'equipment' : 'loan'
  const [edit, setEdit] = useState(false)
  const [confirm, setConfirm] = useState(false)
  const [page, setPage] = useState(1)
  const history = useListingHistory(kind, listing.id, page)
  const status = useListingStatus(kind, listing)
  const panel = useRef<HTMLElement>(null)
  const title = t(listing.is_active ? 'catalogue.retire' : 'catalogue.restore')
  useEffect(() => { panel.current?.focus() }, [edit])

  return (
    <section tabIndex={-1} ref={panel} className="flex min-w-0 flex-col gap-3 wrap-anywhere">
      {edit ? <CatalogueCreatePanel kind={kind} listing={listing} onClose={onClose} /> : (
        <>
          <div className="flex flex-wrap items-center gap-2">
            <h2 className="type-section mr-auto">{listing.name} · {listing.code}</h2>
            <Button type="button" data-testid="catalogue-edit" onClick={() => setEdit(true)}>{t('register.edit')}</Button>
            <Button type="button" variant="secondary" data-testid="catalogue-status" onClick={() => setConfirm(true)}>{title}</Button>
            <Button type="button" variant="ghost" onClick={onClose}>{t('common.close')}</Button>
          </div>
          {status.error && <ErrorState error={status.error} />}
          {confirm && <ConfirmDialog title={title + ' · ' + listing.name}
            detail={t(listing.is_active ? 'catalogue.retireHint' : 'catalogue.restoreHint')}
            confirmLabel={title} cancelLabel={t('officerEdit.cancel')} confirming={status.isPending}
            onCancel={() => setConfirm(false)}
            onConfirm={() => {
              if (!status.isPending) status.mutate(!listing.is_active, { onSuccess: onClose, onError: () => setConfirm(false) })
            }} />}
          <h3 className="font-semibold">{t('catalogue.history')}</h3>
          {history.error && <ErrorState error={history.error} onRetry={() => void history.refetch()} />}
          {history.isLoading && <p role="status">{t('common.loading')}</p>}
          <ol data-testid="catalogue-history" className="divide-y divide-[var(--rule)]">
            {history.data?.data.map(change => (
              <li key={change.id} className="py-2">
                <p>{t('catalogue.event.' + change.action)} · {change.actor_name || UNKNOWN} · {formatTimestamp(change.occurred_at)}</p>
                {[...new Set(change.changed_fields.map(key => t('catalogue.' + fields[key])))].join(', ')}
              </li>
            ))}
          </ol>
          {(page > 1 || (history.data?.meta.last_page ?? 1) > 1) && (
            <div className="flex flex-wrap gap-2">
              <Button type="button" variant="secondary" disabled={page <= 1} onClick={() => setPage(page - 1)}>{t('catalogue.newer')}</Button>
              <Button type="button" variant="secondary" disabled={page >= (history.data?.meta.last_page ?? 1)} onClick={() => setPage(page + 1)}>{t('catalogue.older')}</Button>
            </div>
          )}
        </>
      )}
    </section>
  )
}
