import { useTranslation } from 'react-i18next'
import { CONTROL } from '@/components/controlStyles'

export interface HarvestConfirmation {
  confirmed: boolean
  reason: string
}

export function HarvestException({ crop, value = { confirmed: false, reason: '' }, onChange, pending }: {
  crop?: string
  value?: HarvestConfirmation
  onChange: (value: HarvestConfirmation) => void
  pending: boolean
}) {
  const { t } = useTranslation()
  return (
    <fieldset disabled={pending} className="flex min-w-0 flex-col gap-2">
      <legend className="font-semibold">{crop && <>{crop} · </>}{t('register.harvestException')}</legend>
      <label className="flex min-h-12 items-center gap-3">
        <input type="checkbox" className="size-5 shrink-0" checked={value.confirmed}
          onChange={e => onChange({ ...value, confirmed: e.target.checked })} />
        {t('register.harvestConfirm')}
      </label>
      <label>
        {t('register.harvestReason')}
        <textarea className="block w-full" style={CONTROL} required maxLength={500} value={value.reason}
          onChange={e => onChange({ ...value, reason: e.target.value })} />
      </label>
    </fieldset>
  )
}
