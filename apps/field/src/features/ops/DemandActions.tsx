import { useState } from 'react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { farmMarketDemandsChange, farmMarketDemandsSetLimit } from '@sayla/api-client/endpoints/farm-market'
import type { DemandChange } from '@sayla/api-client/model'

import { workspaceId } from '@/app/workspace'
import { ErrorState } from '@/components/ErrorState'
import { BUTTON_PRIMARY, CONTROL } from '@/components/controlStyles'
import { queryKeys } from '@/lib/queryKeys'
import { useDemandLimit, type Demand } from './useDemand'

export function DemandLimitEditor({ limit }: { limit?: string | null }) {
  const { t } = useTranslation()
  const client = useQueryClient()
  const save = useMutation({
    mutationFn: (quantity_kg: string) => farmMarketDemandsSetLimit(workspaceId(), { quantity_kg }),
    onSuccess: () => client.invalidateQueries({ queryKey: ['demandLimit'] }),
  })
  return <details>
    <summary>{t('demand.limit')}</summary>
    <form className="flex flex-wrap gap-3" onSubmit={e => {
      e.preventDefault()
      if (!save.isPending) save.mutate(String(new FormData(e.currentTarget).get('kg')))
    }}>
      <label>{t('demand.limit')} <input key={limit} name="kg" style={CONTROL} inputMode="decimal" required defaultValue={limit ?? ''} /></label>
      <button style={BUTTON_PRIMARY} disabled={save.isPending}>{t('demand.saveChange')}</button>
      {save.error && <ErrorState error={save.error} />}
      {save.isSuccess && <span role="status">{save.data.data.quantity_kg} kg</span>}
    </form>
  </details>
}

export function DemandActions({ demand, revision }: { demand: Demand, revision: string }) {
  const { t } = useTranslation()
  const client = useQueryClient()
  const limit = useDemandLimit()
  const [action, setAction] = useState('edit')
  const [quantity, setQuantity] = useState(String(demand.quantity_kg))
  const large = limit.data != null && Number(quantity) > Number(limit.data)
  const change = useMutation({
    mutationFn: (input: DemandChange) => farmMarketDemandsChange(workspaceId(), demand.id, input),
    onSuccess: async () => {
      await Promise.all([queryKeys.demand(demand.id), queryKeys.demands('all'), queryKeys.opsHome(), ['tower']]
        .map(queryKey => client.invalidateQueries({ queryKey })))
    },
  })
  return <details>
    <summary>{t('demand.amend')}</summary>
    <form className="grid gap-3" onSubmit={e => {
      e.preventDefault()
      if (change.isPending) return
      const data = new FormData(e.currentTarget)
      const value = (key: string) => String(data.get(key) ?? '').trim()
      change.mutate({
        action, updated_at: revision, reason: value('reason'),
        ...(action === 'edit' ? {
          quantity_kg: quantity.trim(), quantity_confirmed: large && data.has('confirmed'),
          window_start: value('start'), window_end: value('end'),
          quality_note: value('quality') || null, delivery_point: value('delivery') || null,
        } : {}),
      })
    }}>
      <label>{t('demand.amend')} <select style={CONTROL} value={action} onChange={e => setAction(e.target.value)}>
        <option value="edit">{t('demand.editAction')}</option>
        <option value="fill">{t('demand.fillAction')}</option>
        <option value="cancel">{t('demand.cancelAction')}</option>
      </select></label>
      {action === 'edit' && <>
        <label>{t('demand.quantity')} <input style={CONTROL} required inputMode="decimal" value={quantity} onChange={e => setQuantity(e.target.value)} /></label>
        {large && <label><input key={quantity} type="checkbox" name="confirmed" required /> {t('demand.confirmLarge', { limit: limit.data })}</label>}
        {limit.error && <ErrorState error={limit.error} onRetry={() => void limit.refetch()} />}
        <label>{t('demand.windowStart')} <input style={CONTROL} name="start" type="date" required defaultValue={demand.window_start} /></label>
        <label>{t('demand.windowEnd')} <input style={CONTROL} name="end" type="date" required defaultValue={demand.window_end} /></label>
        <label>{t('demand.deliveryPoint')} <input style={CONTROL} name="delivery" maxLength={200} defaultValue={demand.delivery_point ?? ''} /></label>
        <label>{t('demand.qualityNote')} <input style={CONTROL} name="quality" maxLength={500} defaultValue={demand.quality_note ?? ''} /></label>
      </>}
      <label>{t('demand.changeReason')} <input style={CONTROL} name="reason" maxLength={500} required /></label>
      <button style={BUTTON_PRIMARY} disabled={change.isPending}>{t('demand.saveChange')}</button>
      {change.error && <ErrorState error={change.error} />}
    </form>
  </details>
}
