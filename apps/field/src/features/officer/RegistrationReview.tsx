import { useEffect, useRef, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { farmRecordsPhoneCheck } from '@sayla/api-client/endpoints/farm-records'

import { workspaceId } from '@/app/workspace'
import { Button } from '@/components/ui/button'
import { ErrorState } from '@/components/ErrorState'
import { fieldErrorsOf } from '@/lib/apiError'
import { HarvestException, type HarvestConfirmation } from './HarvestException'
import { exceedsLimit, harvestLimit } from './harvestLimit'
import type { useCrops } from './useCrops'
import { formatPlainDate } from '@/lib/format'
import { normalizePhone } from '@/lib/phone'
import type { DraftFile } from '@/lib/plotDocuments'
import type { RegisterForm } from './registerPayload'
import { REGISTER_GROUPS, type RegisterGroup } from './registerProgress'
import type { CropMeasure } from './registerSchema'

export function RegistrationReview({ form, files, measures, crops, cropName, warning, pending, error, needsAcknowledgement, edit, send }: {
  form: RegisterForm
  files: DraftFile[]
  measures: Record<string, CropMeasure>
  crops: ReturnType<typeof useCrops>['crops']
  cropName: (id: string) => string
  warning: boolean
  pending: boolean
  error: unknown
  needsAcknowledgement: boolean
  edit: (step: number) => void
  send: (acknowledged: boolean, reasons: Record<string, string>) => void
}) {
  const { t } = useTranslation()
  const [acknowledged, setAcknowledged] = useState(false)
  const [confirmed, setConfirmed] = useState(false)
  const heading = useRef<HTMLHeadingElement>(null)
  useEffect(() => { heading.current?.focus() }, [])
  const phone = normalizePhone(form.phone)!
  const workspace = workspaceId()
  const check = useQuery({
    queryKey: ['registration-phone', workspace, phone],
    queryFn: () => farmRecordsPhoneCheck(workspace, { phone }),
    enabled: navigator.onLine,
    retry: false,
    gcTime: 0,
  })
  const shared = needsAcknowledgement || check.data?.data.shared
  const [confirmations, setConfirmations] = useState<Record<string, HarvestConfirmation>>({})
  const exceptions = form.cycles.filter((cycle, index) => {
    // A changed limit may be discovered one crop at a time after working offline.
    if (confirmations[cycle.crop_id]) return true
    const field = `cycles.${index}.harvest.exception_reason`
    const limit = harvestLimit(cycle, crops.find(c => c.id === cycle.crop_id))
    return exceedsLimit(cycle.harvest_quantity_kg, limit) || fieldErrorsOf(error, [field]).fields[field]
  })
  const reasons: Record<string, string> = {}
  for (const { crop_id } of exceptions) {
    const response = confirmations[crop_id]
    if (response?.confirmed && response.reason.trim()) reasons[crop_id] = response.reason.trim()
  }
  const blocked = exceptions.some(c => !reasons[c.crop_id]) || pending || (warning && !confirmed) || (shared && !acknowledged)
  const details: Record<RegisterGroup, React.ReactNode> = {
    person: <>{form.given_name} {form.family_name}<br />{phone}</>,
    household: <>{form.household_label || t('register.defaultHousehold', { family: form.family_name })}<br />
      {t(form.is_head ? 'register.isHead' : 'register.notHead')}</>,
    farm: <>{form.farm_label}<br />{form.farm_latitude}, {form.farm_longitude}</>,
    plot: <>{form.plot_label}{form.plot_area_ha && <> · {form.plot_area_ha} ha</>}
      {form.plot_boundary?.length ? <p>{t('register.walkPoints', { n: form.plot_boundary.length })}</p> : null}
      {files.map(file => <p key={file.id}>{file.name}</p>)}</>,
    cycle: form.cycles.map(c => <p key={c.crop_id}>{cropName(c.crop_id)} · {
      measures[c.crop_id] === 'area' ? c.area_ha + ' ha'
        : measures[c.crop_id] === 'tree_count' ? t('register.treeCount') + ' ' + c.tree_count
          : t('register.unitCount') + ' ' + c.unit_count
    }{(c.harvest_start || c.harvest_end) && <> · {formatPlainDate(c.harvest_start)} – {formatPlainDate(c.harvest_end)}</>}</p>),
    harvest: <>{form.cycles.map(c => <p key={c.crop_id}>{cropName(c.crop_id)} · {c.harvest_quantity_kg ? c.harvest_quantity_kg + ' kg' : '—'}</p>)}
      <p>{t('register.confidence')} · {t('confidence.' + form.confidence)}</p></>,
  }

  return (
    <section className="flex min-w-0 max-w-xl flex-col gap-4" data-testid="register-review">
      <h1 ref={heading} tabIndex={-1} className="type-screen-title">{t('register.review')}</h1>
      <dl className="divide-y divide-[var(--rule)]">
        {REGISTER_GROUPS.map((group, index) => (
          <div key={group} className="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-2 py-2">
            <dt className="font-semibold">{t('register.sections.' + group)}</dt>
            <dd className="col-start-1 wrap-anywhere">{details[group]}</dd>
            <dd className="col-start-2 row-span-2 row-start-1">
              <Button type="button" variant="secondary" aria-label={t('register.edit') + ' ' + t('register.sections.' + group)}
                disabled={pending} onClick={() => edit(index)}>
                {t('register.edit')}
              </Button>
            </dd>
          </div>
        ))}
      </dl>
      {exceptions.map(({ crop_id }) => (
        <HarvestException key={crop_id} crop={cropName(crop_id)} pending={pending} value={confirmations[crop_id]}
          onChange={value => setConfirmations({ ...confirmations, [crop_id]: value })} />
      ))}
      {shared && <p role="alert">{t('register.sharedHint')}</p>}
      {(check.isError || !navigator.onLine) && <p role="status">{t('register.offlineCheck')}</p>}
      <label className="flex min-h-12 items-center gap-3">
        <input type="checkbox" className="size-5 shrink-0" disabled={pending} checked={acknowledged}
          onChange={e => setAcknowledged(e.target.checked)} />
        {t('register.sharedConfirm')}
      </label>
      {warning && <>
        <p role="alert">{t('register.checkPosition')}</p>
        <label className="flex min-h-12 items-center gap-3">
          <input type="checkbox" className="size-5 shrink-0" disabled={pending} checked={confirmed}
            onChange={e => setConfirmed(e.target.checked)} />
          {t('register.confirmPosition')}
        </label>
      </>}
      {error != null && !needsAcknowledgement && <div data-testid="register-error">
        <ErrorState error={error} onRetry={blocked ? undefined : () => send(acknowledged, reasons)} />
      </div>}
      <Button type="button" data-testid="register-submit" disabled={blocked} onClick={() => send(acknowledged, reasons)}>
        {t(pending ? 'register.submitting' : 'register.submit')}
      </Button>
    </section>
  )
}
