import { WorkbookDownload } from './WorkbookDownload'
import { DemandLimitEditor } from './DemandActions'
import { useMemo, useRef, useState } from 'react'
import { z } from 'zod'
import { zodResolver } from '@hookform/resolvers/zod'
import { ChevronDown, ChevronUp } from 'lucide-react'
import { useNavigate } from '@tanstack/react-router'
import { createColumnHelper } from '@tanstack/react-table'
import { Notice } from '@sayla/ui/components/notice'
import { useTranslation } from 'react-i18next'

import { DataTable } from '@/components/DataTable'
import { ErrorState } from '@/components/ErrorState'
import { CONTROL } from '@/components/controlStyles'
import { IndicativePill, Loading } from '@/components/controls'
import { FormField as Field } from '@/components/FormField'
import { PageHeader } from '@/components/PageHeader'
import { StatusPill } from '@/components/StatusPill'
import { TableSurface } from '@/components/TableSurface'
import { Button } from '@/components/ui/button'
import { RestoredDraft } from '@/components/RestoredDraft'
import { FormDraftStatus } from '@/components/FormDraftStatus'
import { Select, SelectContent, SelectItem, SelectTrigger } from '@/components/ui/select'
import {
  useCreateDemand,
  useDemandFormOptions,
  useDemandLimit,
  useDemands,
  type Demand,
} from '@/features/ops/useDemand'
import { amountToMinor } from '@/features/ops/surveys/figures'
import { useCurrencies } from '@/features/ops/surveys/useSurveyAdmin'
import { firstFailure } from '@/lib/apiError'
import { formatKg, formatPlainDate, formatPrice } from '@/lib/format'
import { finishDraftWhenSaved } from '@/lib/drafts'
import { hasAtMostDecimals } from '@/lib/decimals'
import { useFieldErrors } from '@/lib/useFieldErrors'
import { usePersistentForm } from '@/lib/usePersistentForm'
import { useSession } from '@/app/session'

/** Spec 7.6 — the order book, plus a create form. */
export function DemandListScreen() {
  const { t, i18n } = useTranslation()
  const navigate = useNavigate()
  const query = useDemands()
  const options = useDemandFormOptions()
  const create = useCreateDemand()
  // shortcut: prices are in the account's default currency; add a currency picker when an account
  // trades in more than one.
  const currencyQuery = useCurrencies()
  const currencies = currencyQuery.data ?? []
  // Without its buyers, crops and currency the form cannot be filled in: say why, with a retry.
  const optionsFailure = firstFailure([options, currencyQuery])
  const currency = currencies.find((c) => c.asset_type.toLowerCase() === 'tzs') ?? currencies.find((c) => c.default_currency) ?? currencies[0]
  const session = useSession()
  const limit = useDemandLimit()
  const [confirmed, setConfirmed] = useState(false)
  const projectScope = session.data?.memberships.find(m => m.role === 'ops' || m.role === 'admin')?.project_id ?? 'project'
  const draft = usePersistentForm('demand-create', projectScope, DEMAND_DEFAULTS, zodResolver(demandSchema))

  const [buyerId, setBuyerId] = draft.field('buyerId')
  const [cropId, setCropId] = draft.field('cropId')
  const [quantity, setQuantity] = draft.field('quantity')
  const large = limit.data != null && Number(quantity) > Number(limit.data)
  const [windowStart, setWindowStart] = draft.field('windowStart')
  const [windowEnd, setWindowEnd] = draft.field('windowEnd')
  const [deliveryPoint, setDeliveryPoint] = draft.field('deliveryPoint')
  const [pricePerKg, setPricePerKg] = draft.field('pricePerKg')
  const [qualityNote, setQualityNote] = draft.field('qualityNote')
  // A submit was tried; cleared once a save is finished (QA #7).
  const touched = draft.touched
  // The API's refusal of a field, as written, under that field; the screen's own check wins while it fails.
  const refusal = useFieldErrors(create.error, draft.setError, (key) => DEMAND_FIELD[key], (field) => DEMAND_INPUT[field])
  const server = (field: keyof typeof DEMAND_DEFAULTS) => draft.formState.errors[field]?.message
  const [createOpen, setCreateOpen] = useState(false)
  /**
   * QA #23. `isPending` only becomes true on the NEXT render, so Enter and a
   * click arriving in one tick both passed the disabled check. A ref latches
   * synchronously and is released when the write settles.
   */
  const inFlight = useRef(false)

  const columns = useMemo(() => {
    const col = createColumnHelper<Demand>()
    return [
      col.accessor('buyer_name', { header: t('demand.colBuyer') }),
      col.accessor('crop_name', { header: t('demand.colCrop') }),
      col.accessor('quantity_kg', {
        header: t('demand.colQuantity'),
        meta: { numeric: true },
        cell: (c) => formatKg(c.getValue()),
      }),
      col.accessor((r) => `${r.window_start}|${r.window_end}`, {
        id: 'window',
        header: t('demand.colWindow'),
        cell: (c) => {
          const [start, end] = String(c.getValue()).split('|')
          return `${formatPlainDate(start)} – ${formatPlainDate(end)}`
        },
      }),
      // Sorted by minor units; shown as Money.
      col.accessor((r) => r.indicative_price_per_kg?.minor ?? null, {
        id: 'indicative_price_per_kg',
        header: t('demand.colPrice'),
        meta: { numeric: true },
        // Prices are indicative, never quotations — and the tag travels with
        // the number rather than trailing it in a parenthesis.
        cell: (c) => (
          <span className="inline-flex flex-wrap items-baseline justify-end gap-2">
            <span className="tabular font-semibold">
              {formatPrice(c.row.original.indicative_price_per_kg, i18n.language)}
            </span>
            <IndicativePill />
          </span>
        ),
      }),
      col.accessor('quality_note', {
        header: t('demand.qualityNote'),
        cell: (c) => c.getValue() ?? '—',
      }),
      col.accessor('status', {
        header: t('demand.colStatus'),
        cell: (c) => <StatusPill kind="demand" status={c.getValue()} />,
      }),
    ]
  }, [t, i18n.language])

  if (query.error) return <ErrorState error={query.error} onRetry={() => void query.refetch()} />

  const quantityError = quantityErrorKey(quantity)
  const priceMinor = pricePerKg.trim() === '' ? null : amountToMinor(pricePerKg.trim(), currency?.decimals ?? 0)
  const priceError = priceErrorKey(pricePerKg) ?? (pricePerKg.trim() !== '' && priceMinor === null ? 'demand.priceNotANumber' : undefined)
  const missing = {
    buyer: touched && buyerId === '',
    crop: touched && cropId === '',
  }

  const errorCount = [
    missing.buyer || server('buyerId'), missing.crop || server('cropId'),
    (touched && quantityError) || server('quantity'), (touched && priceError) || server('pricePerKg'),
    server('windowStart'), server('windowEnd'), server('deliveryPoint'), server('qualityNote'),
  ].filter(Boolean).length

  const submit = () => {
    if ((large && !confirmed) || inFlight.current || create.isPending || !draft.ready || draft.restoredAt !== undefined) return
    draft.touch()
    // Only what cannot be sent stops here. A missing buyer, crop, quantity or
    // date is the API's rule: it is asked, so every refusal arrives at once
    // (QA #19), the dates included, beside the screen's own messages.
    if ((quantityError && quantityError !== 'demand.required') || priceError || !currency) return

    inFlight.current = true
    // kg as the decimal text typed, the price as integer minor units: no floats.
    void finishDraftWhenSaved(create.mutateAsync(
      {
        id: draft.clientRef,
        buyer_id: buyerId,
        crop_id: cropId,
        quantity_kg: quantity.trim(),
        ...(large && confirmed ? { quantity_confirmed: true } : {}),
        window_start: windowStart,
        window_end: windowEnd,
        delivery_point: deliveryPoint.trim() || null,
        quality_note: qualityNote.trim() || null,
        indicative_price_per_kg_minor: priceMinor,
        currency_id: priceMinor === null ? null : currency.id,
      },
    ).then(() => { setConfirmed(false); setCreateOpen(false) }), draft.finish).finally(() => { inFlight.current = false })
  }

  return (
    <section className="flex flex-col gap-5">
      <PageHeader
        title={t('demand.title')}
        actions={
          <Button
            type="button"
            data-testid="demand-create-open"
            aria-expanded={createOpen}
            aria-controls="demand-create-panel"
            variant={createOpen ? 'secondary' : 'primary'}
            onClick={() => {
              create.reset()
              setCreateOpen((open) => !open)
            }}
          >
            {createOpen ? t('common.close') : t('demand.create')}
            {createOpen ? <ChevronUp aria-hidden size={16} /> : <ChevronDown aria-hidden size={16} />}
          </Button>
        }
      />

      {session.data?.memberships.some(m => m.role === 'admin' && !m.revoked_at) && <DemandLimitEditor limit={limit.data} />}
      {limit.error && <ErrorState error={limit.error} onRetry={() => void limit.refetch()} />}
      {createOpen && (
        <section
          id="demand-create-panel"
          data-testid="demand-create-panel"
          className="flex w-full flex-col gap-3 p-4 sm:p-[18px]"
          style={{
            border: '1px solid var(--rule)',
            borderRadius: 'var(--radius-card)',
            background: 'var(--paper)',
          }}
        >
          {/* Closed from the page header's toggle: one Close only (QA #15). */}
          <h2 className="type-section" style={{ color: 'var(--ink-3)' }}>
            {t('demand.createTitle')}
          </h2>

          {/* A real form: eight fields typed then submitted, so Enter has to
              work and a keyboard user must not have to tab past all of them to
              reach the control. QA #11. */}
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
        {optionsFailure.error && (
          <div data-testid="demand-options-error">
            <ErrorState error={optionsFailure.error} onRetry={optionsFailure.retry} />
          </div>
        )}
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-4">
          <Field label={t('demand.buyer')} id="demand-buyer" error={missing.buyer ? t('demand.required') : server('buyerId')} errorTestId="demand-buyer-error">
            <Select value={buyerId} onValueChange={(value) => setBuyerId(value ?? '')}>
              <SelectTrigger id="demand-buyer" data-testid="demand-buyer" className={input}>
                {options.data?.buyers.find((buyer) => buyer.id === buyerId)?.name ?? t('demand.chooseBuyer')}
              </SelectTrigger>
              <SelectContent>
              {(options.data?.buyers ?? []).map((b) => (
                <SelectItem key={b.id} value={b.id}>{b.name}</SelectItem>
              ))}
              </SelectContent>
            </Select>
          </Field>

          <Field label={t('demand.crop')} id="demand-crop" error={missing.crop ? t('demand.required') : server('cropId')} errorTestId="demand-crop-error">
            <Select value={cropId} onValueChange={(value) => setCropId(value ?? '')}>
              <SelectTrigger id="demand-crop" data-testid="demand-crop" className={input}>
                {options.data?.crops.find((crop) => crop.id === cropId)?.name ?? t('demand.chooseCrop')}
              </SelectTrigger>
              <SelectContent>
              {(options.data?.crops ?? []).map((c) => (
                <SelectItem key={c.id} value={c.id}>{c.name}</SelectItem>
              ))}
              </SelectContent>
            </Select>
          </Field>

          <Field label={t('demand.quantity')} id="demand-quantity" error={touched && quantityError ? t(quantityError) : server('quantity')} errorTestId="demand-quantity-error">
            <input id="demand-quantity" data-testid="demand-quantity" inputMode="decimal" value={quantity} onChange={(e) => { setConfirmed(false); setQuantity(e.target.value) }} className={input} style={CONTROL} />
          </Field>

          {large && <label><input type="checkbox" checked={confirmed} onChange={e => setConfirmed(e.target.checked)} /> {t('demand.confirmLarge', { limit: limit.data })}</label>}
          <Field label={currency ? t('demand.pricePerKgIn', { currency: currency.asset_type.toUpperCase() }) : t('demand.pricePerKg')} id="demand-price" error={touched && priceError ? t(priceError) : server('pricePerKg')} errorTestId="demand-price-error">
            <input id="demand-price" data-testid="demand-price" inputMode="decimal" value={pricePerKg} onChange={(e) => setPricePerKg(e.target.value)} className={input} style={CONTROL} />
          </Field>

          <Field label={t('demand.windowStart')} id="demand-window-start" error={server('windowStart')} errorTestId="demand-window-start-error">
            <input id="demand-window-start" data-testid="demand-window-start" type="date" value={windowStart} onChange={(e) => setWindowStart(e.target.value)} className={input} style={CONTROL} />
          </Field>

          <Field label={t('demand.windowEnd')} id="demand-window-end" error={server('windowEnd')} errorTestId="demand-window-end-error">
            <input id="demand-window-end" data-testid="demand-window-end" type="date" min={windowStart || undefined} value={windowEnd} onChange={(e) => setWindowEnd(e.target.value)} className={input} style={CONTROL} />
          </Field>

          <Field label={t('demand.deliveryPoint')} id="demand-delivery" error={server('deliveryPoint')} errorTestId="demand-delivery-error">
            <input id="demand-delivery" data-testid="demand-delivery" value={deliveryPoint} onChange={(e) => setDeliveryPoint(e.target.value)} className={input} style={CONTROL} />
          </Field>

          <Field label={t('demand.qualityNote')} id="demand-quality-note" error={server('qualityNote')} errorTestId="demand-quality-note-error">
            <input id="demand-quality-note" data-testid="demand-quality-note" value={qualityNote} onChange={(e) => setQualityNote(e.target.value)} className={input} style={CONTROL} />
          </Field>
        </div>

        {create.isError && refusal != null && (
          <div data-testid="demand-create-error">
            <ErrorState error={refusal} onRetry={() => void finishDraftWhenSaved(create.mutateAsync(create.variables!).then(() => { setConfirmed(false); setCreateOpen(false) }), draft.finish)} />
          </div>
        )}

            <Button
              type="submit"
              data-testid="demand-create-submit"
              disabled={draft.restoredAt !== undefined || !draft.ready || !currency || create.isPending}
              className="w-fit"
            >
              {create.isPending ? t('demand.creating') : t('demand.create')}
            </Button>
          </form>
        </section>
      )}

      {/* The form closes on a save (QA #7), so the screen says it. */}
      {create.isSuccess && !createOpen && (
        <div data-testid="demand-saved">
          <Notice variant="success" title={t('demand.created')} />
        </div>
      )}

      {query.isLoading ? (
        <Loading testId="demand-loading" />
      ) : (
        <TableSurface>
          {query.demands.length > 0 && <WorkbookDownload name="ruaha-demand"
            label={t('extra.exportDemand', { count: query.demands.length })}
            rows={() => [
              [t('demand.colBuyer'), t('demand.colCrop'), t('demand.colQuantity'), t('demand.windowStart'),
                t('demand.windowEnd'), t('demand.colPrice'), t('demand.colStatus')],
              ...query.demands.map(d => [d.buyer_name, d.crop_name, Number(d.quantity_kg), d.window_start,
                d.window_end, formatPrice(d.indicative_price_per_kg, i18n.language), t(`demandStatus.${d.status}`)]),
            ]} />}
          <DataTable
            columns={columns}
            data={query.demands}
            testId="demand-table"
            rowTestId="demand-row"
            onRowClick={(row) => void navigate({ to: '/ops/demand/$demandId', params: { demandId: row.id } })}
            empty={{ title: t('demand.noneTitle'), detail: t('demand.noneDetail') }}
          />
        </TableSurface>
      )}
    </section>
  )
}

const demandSchema = z.object({
  buyerId: z.string(), cropId: z.string(), quantity: z.string(), windowStart: z.string(),
  windowEnd: z.string(), deliveryPoint: z.string(), pricePerKg: z.string(), qualityNote: z.string(),
})
const DEMAND_DEFAULTS = {
  buyerId: '', cropId: '', quantity: '', windowStart: '', windowEnd: '',
  deliveryPoint: '', pricePerKg: '', qualityNote: '',
}

const input = 'w-full'

/**
 * `quantity_kg` and `indicative_price_per_kg` are both `numeric(12,2)`, which
 * rounds a third decimal silently instead of refusing it — so the form refuses
 * it. And both travel as text: `Number('12,5')` is NaN, which the create hook
 * sent as a null price, dropping what was typed. A comma is refused with a
 * message, not guessed at. Returns an i18n key, or undefined when the value is
 * fine.
 */
function quantityErrorKey(value: string): string | undefined {
  const text = value.trim()
  if (text === '') return 'demand.required'
  const n = Number(text)
  if (!Number.isFinite(n)) return 'demand.notANumber'
  if (!(n > 0)) return 'demand.positive'
  if (n > 9999999999.99) return 'demand.limit'
  if (!hasAtMostDecimals(n, 2)) return 'demand.twoDecimals'
  return undefined
}

/** The price is optional; when given it has to be a real, sendable figure. */
function priceErrorKey(value: string): string | undefined {
  const text = value.trim()
  if (text === '') return undefined
  const n = Number(text)
  if (!Number.isFinite(n)) return 'demand.priceNotANumber'
  // A negative price is left to the API: it is refused with its own message, not a client copy.
  if (!hasAtMostDecimals(n, 2)) return 'demand.twoDecimals'
  return undefined
}

/** The form field each API key belongs to, and its input. */
const DEMAND_FIELD: Record<string, keyof typeof DEMAND_DEFAULTS> = {
  buyer_id: 'buyerId', crop_id: 'cropId', quantity_kg: 'quantity', window_start: 'windowStart',
  window_end: 'windowEnd', delivery_point: 'deliveryPoint', quality_note: 'qualityNote',
  indicative_price_per_kg_minor: 'pricePerKg', currency_id: 'pricePerKg',
}
const DEMAND_INPUT: Record<string, string> = {
  buyerId: 'demand-buyer', cropId: 'demand-crop', quantity: 'demand-quantity', windowStart: 'demand-window-start',
  windowEnd: 'demand-window-end', deliveryPoint: 'demand-delivery', qualityNote: 'demand-quality-note', pricePerKg: 'demand-price',
}
