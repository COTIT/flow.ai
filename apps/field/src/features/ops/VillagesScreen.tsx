import { useEffect, useMemo, useRef, useState } from 'react'
import { z } from 'zod'
import { zodResolver } from '@hookform/resolvers/zod'
import { ChevronDown, ChevronUp } from 'lucide-react'
import { createColumnHelper } from '@tanstack/react-table'
import { Notice } from '@sayla/ui/components/notice'
import { useTranslation } from 'react-i18next'

import { DataTable } from '@/components/DataTable'
import { ErrorState } from '@/components/ErrorState'
import { RestoredDraft } from '@/components/RestoredDraft'
import { FormDraftStatus } from '@/components/FormDraftStatus'
import { FormField as Field } from '@/components/FormField'
import { PageHeader } from '@/components/PageHeader'
import { TableSurface } from '@/components/TableSurface'
import { CONTROL } from '@/components/controlStyles'
import { Loading } from '@/components/controls'
import { Button } from '@/components/ui/button'
import { Select, SelectContent, SelectItem, SelectTrigger } from '@/components/ui/select'
import {
  useCapacityHistory,
  useCreateVillage,
  useSetVillageCapacity,
  useVillageCapacity,
  type VillageCapacity,
} from '@/features/ops/useOpsReference'
import { VillageOfficers } from '@/features/ops/VillageOfficers'
import { useFarmLocation } from '@/features/officer/useFarmLocation'
import { useSession } from '@/app/session'
import { finishDraftWhenSaved } from '@/lib/drafts'
import { DISPLAY_TIMEZONE, formatFactor, formatKw, formatPlainDate } from '@/lib/format'
import { useFieldErrors } from '@/lib/useFieldErrors'
import { usePersistentForm } from '@/lib/usePersistentForm'

/** Absent is not zero: a village with no capacity row has no figure, not 0 kW. */
const DASH = '—'

/**
 * Spec 7.9 — villages, with `village_capacity` showing `basis` and
 * `simultaneity_factor` EXPLICITLY.
 *
 * Capacity is planned, never measured. `capacity_basis` has no 'measured'
 * value on purpose, and the basis is rendered beside every figure so a planned
 * number can never be read as a metered one.
 */
export function VillagesScreen() {
  const { t } = useTranslation()
  const query = useVillageCapacity()
  const [createOpen, setCreateOpen] = useState(false)
  // The village whose capacity is being set, or null.
  const [capacityFor, setCapacityFor] = useState<VillageCapacity | null>(null)
  // The panel closes on a saved capacity, so the screen says it; opening a panel again clears it.
  const [capacitySaved, setCapacitySaved] = useState(false)
  // Likewise a new village: the form closes on save (QA #7), so the screen says it.
  const [villageSaved, setVillageSaved] = useState(false)

  const columns = useMemo(() => {
    const col = createColumnHelper<VillageCapacity>()
    return [
      col.accessor('name', { header: t('villages.colName') }),
      col.accessor('code', { header: t('villages.colCode') }),
      /*
        Never presented as measured — and the basis lives INSIDE the capacity
        cell rather than in a column of its own, so no sort can separate a
        planned figure from the word that says it is planned.
      */
      col.accessor('capacity_kw', {
        header: t('villages.colCapacity'),
        meta: { numeric: true },
        cell: (c) => (
          <span className="inline-flex flex-wrap items-baseline justify-end gap-2">
            <span className="tabular font-semibold">
              {c.getValue() === null ? DASH : formatKw(c.getValue() as number)}
            </span>
            <span
              data-testid="village-basis"
              className="type-column-label px-2 py-[3px]"
              style={{
                border: '1px solid var(--rule-2)',
                borderRadius: 'var(--radius-pill)',
                background: 'var(--paper)',
                color: 'var(--ink-2)',
                fontWeight: 700,
              }}
            >
              {c.row.original.basis === null
                ? DASH
                : t(`capacityBasis.${c.row.original.basis}`)}
            </span>
          </span>
        ),
      }),
      col.accessor('simultaneity_factor', {
        header: t('villages.colSimultaneity'),
        meta: { numeric: true },
        cell: (c) => <span className="tabular">{formatFactor(c.getValue())}</span>,
      }),
      col.accessor('effective_from', {
        header: t('villages.colEffectiveFrom'),
        cell: (c) => (c.getValue() ? formatPlainDate(c.getValue() as string) : DASH),
      }),
      col.display({
        id: 'set-capacity',
        header: () => <span className="sr-only">{t('villages.setCapacity')}</span>,
        cell: (c) => (
          <Button
            type="button"
            size="sm"
            variant="secondary"
            data-testid="village-set-capacity"
            onClick={() => {
              setCreateOpen(false)
              setCapacitySaved(false)
              setVillageSaved(false)
              setCapacityFor(c.row.original)
            }}
          >
            {t('villages.setCapacity')}
          </Button>
        ),
      }),
    ]
  }, [t])

  if (query.error) return <ErrorState error={query.error} onRetry={() => void query.refetch()} />

  return (
    <section className="flex flex-col gap-4">
      <PageHeader
        title={t('villages.title')}
        description={<span data-testid="villages-note">{t('villages.plannedNote')}</span>}
        actions={
          <Button
            type="button"
            data-testid="village-create-open"
            aria-expanded={createOpen}
            aria-controls="village-create-panel"
            variant={createOpen ? 'secondary' : 'primary'}
            onClick={() => {
              setCapacityFor(null)
              setCapacitySaved(false)
              setVillageSaved(false)
              setCreateOpen((open) => !open)
            }}
          >
            {createOpen ? t('common.close') : t('villages.create')}
            {createOpen ? <ChevronUp aria-hidden size={16} /> : <ChevronDown aria-hidden size={16} />}
          </Button>
        }
      />

      {createOpen && (
        <VillageCreatePanel
          onClose={() => setCreateOpen(false)}
          onSaved={() => {
            setCreateOpen(false)
            setVillageSaved(true)
          }}
        />
      )}
      {capacityFor && (
        <VillageCreatePanel
          key={capacityFor.id}
          village={capacityFor}
          onClose={() => setCapacityFor(null)}
          onSaved={() => {
            setCapacityFor(null)
            setCapacitySaved(true)
          }}
        />
      )}
      {villageSaved && (
        <div data-testid="village-saved">
          <Notice variant="success" title={t('villages.created')} />
        </div>
      )}
      {capacitySaved && (
        <div data-testid="village-capacity-saved">
          <Notice variant="success" title={t('villages.capacitySaved')} />
        </div>
      )}

      {query.isLoading ? (
        <Loading testId="villages-loading" />
      ) : (
        <TableSurface>
          <DataTable
            columns={columns}
            data={query.data ?? []}
            mobileCards
            testId="villages-table"
            rowTestId="village-row"
            empty={{ title: t('villages.noneTitle'), detail: t('villages.noneDetail') }}
          />
        </TableSurface>
      )}

      <VillageOfficers villages={query.data ?? []} />

      <p className="type-note" style={{ color: 'var(--ink-3)' }}>{t('villages.simultaneityNote')}</p>
    </section>
  )
}

const villageSchema = z.object({
  name: z.string(), code: z.string(), latitude: z.string(), longitude: z.string(),
  capacityKw: z.string(), basis: z.string(), simultaneity: z.string(),
  sourceNote: z.string(), effectiveFrom: z.string(),
})
const VILLAGE_DEFAULTS = {
  name: '', code: '', latitude: '', longitude: '',
  capacityKw: '', basis: 'planned', simultaneity: '1', sourceNote: '', effectiveFrom: '',
}
const BASES = ['planned', 'nameplate'] as const

/** The form field each API key belongs to; a new village sends its capacity nested as `capacity.*`. */
const VILLAGE_FIELD: Record<string, keyof typeof VILLAGE_DEFAULTS> = {
  name: 'name', code: 'code', latitude: 'latitude', longitude: 'longitude',
  capacity_kw: 'capacityKw', basis: 'basis', simultaneity_factor: 'simultaneity',
  source_note: 'sourceNote', effective_from: 'effectiveFrom',
}
const villageFieldOf = (key: string) => VILLAGE_FIELD[key.replace(/^capacity\./, '')]
const VILLAGE_INPUT: Record<keyof typeof VILLAGE_DEFAULTS, string> = {
  name: 'village-name', code: 'village-code', latitude: 'village-latitude', longitude: 'village-longitude',
  capacityKw: 'village-capacity', basis: 'village-basis-select', simultaneity: 'village-simultaneity',
  sourceNote: 'village-source-note', effectiveFrom: 'village-effective-from',
}

/**
 * Only the SHAPE of a number is checked here: `Number('25,5')` is NaN and
 * would reach the RPC as a cast error. Ranges — capacity not negative, the
 * factor in (0, 1], GPS bounds — are the columns' checks, and their messages
 * are shown as the database words them. Returns an i18n key or undefined.
 */
function numberErrorKey(value: string, required: boolean): string | undefined {
  const text = value.trim()
  if (text === '') return required ? 'villages.required' : undefined
  return Number.isFinite(Number(text)) ? undefined : 'villages.notANumber'
}

/**
 * Ops adds a village together with its first PLANNED capacity — one call,
 * because a village with no capacity has no energy figures and is missing
 * from the Tower. Capacity is planned or nameplate, never measured.
 *
 * Given a `village`, the same panel records a new current capacity for it
 * (capacity fields only); the API keeps the previous one as history.
 */
function VillageCreatePanel({ onClose, onSaved = onClose, village }: { onClose: () => void; onSaved?: () => void; village?: VillageCapacity }) {
  const { t } = useTranslation()
  const createVillage = useCreateVillage()
  const setCapacity = useSetVillageCapacity()
  const create = village ? setCapacity : createVillage
  const session = useSession()
  const projectId = session.data?.memberships.find((m) => m.role === 'ops' || m.role === 'admin')?.project_id
  // A new capacity starts from the current one (QA #22), not from 1.000.
  const defaults = village
    ? {
        ...VILLAGE_DEFAULTS,
        capacityKw: village.capacity_kw === null ? '' : String(village.capacity_kw),
        sourceNote: village.source_note ?? '',
        effectiveFrom: village.effective_from ?? '',
        basis: village.basis ?? VILLAGE_DEFAULTS.basis,
        simultaneity: village.simultaneity_factor === null ? VILLAGE_DEFAULTS.simultaneity : String(Number(village.simultaneity_factor)),
      }
    : VILLAGE_DEFAULTS
  const draft = usePersistentForm(
    village ? 'village-capacity' : 'village-create',
    village?.id ?? projectId ?? 'project',
    defaults,
    zodResolver(villageSchema),
  )

  const [name, setName] = draft.field('name')
  const [code, setCode] = draft.field('code')
  const [latitude, setLatitude] = draft.field('latitude')
  const [longitude, setLongitude] = draft.field('longitude')
  const [capacityKw, setCapacityKw] = draft.field('capacityKw')
  const [basis, setBasis] = draft.field('basis')
  const [simultaneity, setSimultaneity] = draft.field('simultaneity')
  const [sourceNote, setSourceNote] = draft.field('sourceNote')
  const [effectiveFrom, setEffectiveFrom] = draft.field('effectiveFrom')
  const [showHistory, setShowHistory] = useState(false)
  const [confirmedDate, setConfirmedDate] = useState('')
  const scheduled = effectiveFrom > todayInTanzania()
  const touched = draft.touched
  // Asked for, never automatic: ops may be setting up a village from the office.
  const location = useFarmLocation(false)
  useEffect(() => {
    if (!location.coords) return
    setLatitude(location.coords.latitude)
    setLongitude(location.coords.longitude)
    // Only a new reading fills the fields; the setters change every render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [location.coords])
  const gpsMessage = ({ denied: 'register.gpsDenied', error: 'register.gpsError' } as Record<string, string | undefined>)[location.status]
  // Latched synchronously: `isPending` only turns true on the next render.
  const inFlight = useRef(false)

  const errors = {
    name: !village && name.trim() === '' ? 'villages.required' : undefined,
    code: !village && code.trim() === '' ? 'villages.required' : undefined,
    latitude: numberErrorKey(latitude.replace(',', '.'), false),
    longitude: numberErrorKey(longitude.replace(',', '.'), false),
    capacity: numberErrorKey(capacityKw, true),
    simultaneity: numberErrorKey(simultaneity, false),
  }
  // The API's refusal of a field, as written; the screen's own check wins while it fails.
  const refusal = useFieldErrors(create.error, draft.setError, villageFieldOf, (field) => VILLAGE_INPUT[field as keyof typeof VILLAGE_INPUT])
  const server = (field: keyof typeof VILLAGE_DEFAULTS) => draft.formState.errors[field]?.message
  const shown = (key: keyof typeof errors, field: keyof typeof VILLAGE_DEFAULTS = key as keyof typeof VILLAGE_DEFAULTS) =>
    (touched && errors[key] ? t(errors[key]!) : undefined) ?? server(field)

  const errorCount = [
    shown('name'), shown('code'), shown('latitude'), shown('longitude'), shown('capacity', 'capacityKw'),
    shown('simultaneity'), server('basis'), server('effectiveFrom'), server('sourceNote'),
  ].filter(Boolean).length

  const submit = () => {
    if (inFlight.current || create.isPending || !draft.ready || draft.restoredAt !== undefined) return
    draft.touch()
    if (Object.values(errors).some(Boolean) || !projectId || (scheduled && confirmedDate !== effectiveFrom)) return

    inFlight.current = true
    const capacity = {
      capacity_kw: capacityKw.trim(),
      basis: basis as (typeof BASES)[number],
      simultaneity_factor: simultaneity.trim(),
      source_note: sourceNote.trim(),
      effective_from: effectiveFrom,
    }
    const save = village
      ? setCapacity.mutateAsync({ villageId: village.id, id: draft.clientRef, capacity }).then(onSaved)
      : createVillage.mutateAsync({
          id: draft.clientRef,
          project_id: projectId,
          name: name.trim(),
          code: code.trim(),
          latitude: latitude.trim().replace(',', '.'),
          longitude: longitude.trim().replace(',', '.'),
          capacity,
        }).then(onSaved)
    void finishDraftWhenSaved(save, draft.finish).finally(() => { inFlight.current = false })
  }

  /** "Try again": the save that failed, unchanged (same id, same body), the same way as submit. */
  const retry = () => {
    const save = village
      ? setCapacity.mutateAsync(setCapacity.variables!).then(onSaved)
      : createVillage.mutateAsync(createVillage.variables!).then(onSaved)
    void finishDraftWhenSaved(save, draft.finish)
  }

  return (
    <section
      id="village-create-panel"
      data-testid="village-create-panel"
      className="flex w-full flex-col gap-3 p-4 sm:p-[18px]"
      style={{ border: '1px solid var(--rule)', borderRadius: 'var(--radius-card)', background: 'var(--paper)' }}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="type-section" style={{ color: 'var(--ink-3)' }}>
          {village ? t('villages.capacityTitle', { name: village.name }) : t('villages.createTitle')}
        </h2>
        {/* A new village closes from the page header's toggle; one Close only (QA #15). */}
        {village && (
          <Button type="button" data-testid="village-create-close" variant="ghost" size="sm" onClick={onClose}>
            {t('common.close')}
          </Button>
        )}
      </div>

      {village && <details onToggle={e => setShowHistory(e.currentTarget.open)}>
        <summary className="min-h-11 cursor-pointer">{t('villages.history')}</summary>
        {showHistory && <CapacityHistory village={village} />}
      </details>}
      <form
        className="flex flex-col gap-3"
        noValidate
        onSubmit={(e) => {
          e.preventDefault()
          submit()
        }}
      >
        {draft.restoredAt !== undefined && <RestoredDraft savedAt={draft.restoredAt} onContinue={draft.continueDraft} onDiscard={draft.finish} />}
        <FormDraftStatus dirty={draft.dirty} storageError={draft.storageError} errorCount={errorCount} />
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-4">
          {!village && (<>
          <Field label={t('villages.name')} id="village-name" error={shown('name')} errorTestId="village-name-error">
            <input id="village-name" data-testid="village-name" value={name} onChange={(e) => setName(e.target.value)} className="w-full" style={CONTROL} />
          </Field>
          <Field label={t('villages.code')} id="village-code" error={shown('code')} errorTestId="village-code-error">
            <input id="village-code" data-testid="village-code" value={code} onChange={(e) => setCode(e.target.value)} className="w-full" style={CONTROL} />
          </Field>
          <Field label={t('villages.latitude')} id="village-latitude" hint={t('villages.gpsHint')} error={shown('latitude')} errorTestId="village-latitude-error">
            <input id="village-latitude" data-testid="village-latitude" inputMode="decimal" value={latitude} onChange={(e) => setLatitude(e.target.value)} className="w-full" style={CONTROL} />
          </Field>
          <Field label={t('villages.longitude')} id="village-longitude" error={shown('longitude')} errorTestId="village-longitude-error">
            <input id="village-longitude" data-testid="village-longitude" inputMode="decimal" value={longitude} onChange={(e) => setLongitude(e.target.value)} className="w-full" style={CONTROL} />
          </Field>
          {location.status !== 'unsupported' && (
            <div className="flex flex-wrap items-center gap-2 sm:col-span-2 xl:col-span-4">
              {gpsMessage && (
                <span data-testid="village-gps-status" className="type-note" style={{ color: 'var(--ink-2)' }}>{t(gpsMessage)}</span>
              )}
              <Button
                type="button"
                variant="secondary"
                size="sm"
                data-testid="village-use-location"
                disabled={location.status === 'acquiring'}
                onClick={location.retry}
              >
                {t(gpsMessage ? 'register.gpsRetry' : 'register.gpsUseCurrent')}
              </Button>
            </div>
          )}
          </>)}

          <Field label={t('villages.capacity')} id="village-capacity" error={shown('capacity', 'capacityKw')} errorTestId="village-capacity-error">
            <input id="village-capacity" data-testid="village-capacity" inputMode="decimal" value={capacityKw} onChange={(e) => setCapacityKw(e.target.value)} className="w-full" style={CONTROL} />
          </Field>
          <Field label={t('villages.basis')} id="village-basis-select" error={server('basis')} errorTestId="village-basis-error">
            <Select value={basis} onValueChange={(value) => setBasis(value ?? 'planned')}>
              <SelectTrigger id="village-basis-select" data-testid="village-basis-select" className="w-full">
                {t(`capacityBasis.${basis}`)}
              </SelectTrigger>
              <SelectContent>
                {BASES.map((b) => <SelectItem key={b} value={b}>{t(`capacityBasis.${b}`)}</SelectItem>)}
              </SelectContent>
            </Select>
          </Field>
          <Field label={t('villages.simultaneity')} id="village-simultaneity" hint={t('villages.simultaneityHint')} error={shown('simultaneity')} errorTestId="village-simultaneity-error">
            <input id="village-simultaneity" data-testid="village-simultaneity" inputMode="decimal" value={simultaneity} onChange={(e) => setSimultaneity(e.target.value)} className="w-full" style={CONTROL} />
          </Field>
          <Field label={t('villages.effectiveFrom')} id="village-effective-from" error={server('effectiveFrom')} errorTestId="village-effective-from-error">
            <input id="village-effective-from" data-testid="village-effective-from" type="date" value={effectiveFrom} onChange={(e) => { setConfirmedDate(''); setEffectiveFrom(e.target.value) }} className="w-full" style={CONTROL} />
          </Field>
          <Field label={t('villages.sourceNote')} id="village-source-note" error={server('sourceNote')} errorTestId="village-source-note-error">
            <input id="village-source-note" data-testid="village-source-note" value={sourceNote} onChange={(e) => setSourceNote(e.target.value)} className="w-full" style={CONTROL} />
          </Field>
        </div>

        {scheduled && <label className="flex min-h-11 items-center gap-2">
          <input type="checkbox" data-testid="confirm-schedule" checked={confirmedDate === effectiveFrom}
            onChange={e => setConfirmedDate(e.target.checked ? effectiveFrom : '')} />
          {t('villages.confirmSchedule', { date: formatPlainDate(effectiveFrom) })}
        </label>}
        {!village && <p className="type-note" style={{ color: 'var(--ink-3)' }}>{t('villages.officerNote')}</p>}

        {create.isError && refusal != null && (
          <div data-testid="village-create-error">
            <ErrorState error={refusal} onRetry={retry} />
          </div>
        )}

        <Button type="submit" data-testid="village-create-submit" disabled={draft.restoredAt !== undefined || !draft.ready || create.isPending || (scheduled && confirmedDate !== effectiveFrom)} className="w-fit">
          {create.isPending ? t('villages.creating') : t(village ? 'villages.setCapacity' : 'villages.create')}
        </Button>
      </form>
    </section>
  )
}

function todayInTanzania() {
  return new Intl.DateTimeFormat('sv-SE', { timeZone: DISPLAY_TIMEZONE }).format(new Date())
}

function CapacityHistory({ village }: { village: VillageCapacity }) {
  const { t } = useTranslation()
  const history = useCapacityHistory(village.id)
  if (history.error) return <ErrorState error={history.error} onRetry={() => void history.refetch()} />
  if (history.isLoading) return <Loading />
  const today = todayInTanzania()
  return <ol className="grid gap-3">
    {history.data?.map(row => (
      <li key={row.id} className="flex flex-wrap gap-2 wrap-anywhere">
        <strong>{t(row.id === village.capacity_id ? 'villages.currentFigure' :
          row.effective_from > today ? 'villages.scheduledFigure' : 'villages.previousFigure')}</strong>
        <span>{formatPlainDate(row.effective_from)}</span>
        <span>{formatKw(Number(row.capacity_kw))} · {t(`capacityBasis.${row.basis}`)} · {formatFactor(row.simultaneity_factor)}</span>
        {row.source_note && <span>{row.source_note}</span>}
      </li>
    ))}
  </ol>
}
