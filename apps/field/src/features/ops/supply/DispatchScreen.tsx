import { useRef, useState, type FormEvent, type ReactNode } from 'react'
import { Link } from '@tanstack/react-router'
import { Notice } from '@verzo/ui/components/notice'
import { useTranslation } from 'react-i18next'

import { ConfirmDialog } from '@/components/ConfirmDialog'
import { EmptyState } from '@/components/EmptyState'
import { ErrorState } from '@/components/ErrorState'
import { fieldErrorsOf } from '@/lib/apiError'
import { errorText } from '@/lib/errors'
import { FormField } from '@/components/FormField'
import { PageHeader } from '@/components/PageHeader'
import { CONTROL } from '@/components/controlStyles'
import { Card, Loading } from '@/components/controls'
import { Button } from '@/components/ui/button'
import { BuyHarvestCard } from '@/features/ops/supply/BuyHarvestCard'
import {
  type DispatchInput,
  useCreateWarehouse,
  useDispatch,
  useDispatchOptions,
  useLotStock,
  useSupplyTransfers,
} from '@/features/ops/supply/useSupply'
import { formatKg, formatTimestamp, UNKNOWN } from '@/lib/format'
import { newUuid } from '@/lib/ids'

const STEPS = ['buy', 'send'] as const

/**
 * `/ops/dispatch` in two steps (QA #10): 1 buy harvest into a raw lot; 2 send lot stock to a shop over a
 * live link, with the transfers sent so far. Each empty list and disabled button says why.
 */
export function DispatchScreen() {
  const { t } = useTranslation()
  const options = useDispatchOptions()
  const transfers = useSupplyTransfers()
  const dispatch = useDispatch()

  const [step, setStep] = useState<(typeof STEPS)[number]>('buy')
  const [input, setInput] = useState<DispatchInput>({ linkId: '', lotId: '', warehouseId: '', quantity: '' })
  const [confirming, setConfirming] = useState(false)
  /** Set on the tap itself: a second tap before React re-renders the button disabled must not send twice. */
  const sending = useRef(false)
  /**
   * Kept until a transfer is sent, edits included: if a send landed but its reply was lost, a resend with a
   * changed body is refused (422) instead of moving the stock twice.
   */
  const idempotencyKey = useRef(newUuid())
  const stock = useLotStock(input.lotId)

  // The API lists live links only.
  const live = options.data?.links ?? []
  const receiving = options.data?.receiving_warehouses ?? []
  const warehouseName = (id: string) => receiving.find((w) => w.id === id)?.name ?? UNKNOWN
  const available = new Set(stock.data?.filter((row) => Number(row.available) > 0).map((row) => row.warehouse_id))
  const warehouses = input.lotId ? receiving.filter((w) => available.has(w.id)) : options.data?.warehouses ?? []
  // The API's refusal of a field is shown under it; an edit clears it, and a shown success.
  const refused = fieldErrorsOf(dispatch.error, (key) => DISPATCH_INPUT[key])
  const fieldError = (id: string) => (refused.fields[id] ? errorText(refused.fields[id], t) : undefined)
  const set = (key: keyof DispatchInput) => (e: { target: { value: string } }) => {
    setInput((now) => ({ ...now, [key]: e.target.value, ...(key === 'lotId' && { warehouseId: '' }) }))
    if (dispatch.isError || dispatch.isSuccess) dispatch.reset()
  }
  const ready = !stock.error && !options.error && live.some((link) => link.id === input.linkId)
    && options.data?.lots.some((lot) => lot.id === input.lotId)
    && warehouses.some((w) => w.id === input.warehouseId) && input.quantity.trim() !== ''

  const confirm = () => {
    if (sending.current || !ready) return
    sending.current = true
    dispatch.mutate({ ...input, idempotencyKey: idempotencyKey.current }, {
      onSuccess: () => {
        idempotencyKey.current = newUuid()
        setInput((now) => ({ ...now, quantity: '' }))
      },
      onSettled: () => {
        sending.current = false
        setConfirming(false)
      },
    })
  }

  const loadError = options.error
  const lots = options.data?.lots ?? []
  const select = (key: keyof DispatchInput, id: string, label: string, rows: { id: string; label: string }[], empty: ReactNode) => (
    <FormField label={label} id={id} error={fieldError(id)} errorTestId={`${id}-error`}>
      <select
        id={id}
        data-testid={id}
        value={rows.some((r) => r.id === input[key]) ? input[key] : ''}
        aria-invalid={!!fieldError(id)}
        aria-describedby={fieldError(id) ? `${id}-error` : undefined}
        onChange={set(key)}
        className="w-full"
        style={CONTROL}
      >
        <option value="">{t('supply.choose')}</option>
        {rows.map((r) => (
          <option key={r.id} value={r.id}>
            {r.label}
          </option>
        ))}
      </select>
      {rows.length === 0 && empty}
    </FormField>
  )
  const why = (testId: string, text: string) => (
    <p data-testid={testId} className="type-note" style={{ color: 'var(--ink-2)' }}>
      {text}
    </p>
  )

  return (
    <section data-testid="dispatch-screen" className="flex flex-col gap-4">
      <PageHeader title={t('supply.dispatchTitle')} description={t('supply.dispatchIntro')} />
      <div
        role="tablist"
        aria-label={t('supply.stepsLabel')}
        className="grid w-full grid-cols-2 gap-1 p-1 sm:w-fit"
        style={{ border: '1px solid var(--rule)', borderRadius: 'var(--radius-pill)', background: 'var(--paper)' }}
      >
        {STEPS.map((s) => (
          <button
            key={s}
            type="button"
            role="tab"
            aria-selected={s === step}
            data-testid={`dispatch-tab-${s}`}
            onClick={() => setStep(s)}
            className="px-4 font-semibold leading-tight"
            style={{
              minHeight: 40,
              borderRadius: 'var(--radius-pill)',
              border: 0,
              background: s === step ? 'var(--primary)' : 'transparent',
              color: s === step ? '#fff' : 'var(--ink-2)',
              fontSize: 14,
              fontFamily: 'inherit',
            }}
          >
            {t(s === 'buy' ? 'supply.stepBuy' : 'supply.stepSend')}
          </button>
        ))}
      </div>

      {options.data && !loadError && !receiving.length && (
        <WarehouseSetup canCreate={options.data.can_create_warehouse} />
      )}
      {step === 'buy' ? (
        loadError ? (
          <ErrorState error={loadError} onRetry={() => void options.refetch()} />
        ) : !options.data ? (
          <Loading testId="dispatch-loading" />
        ) : (
          <BuyHarvestCard warehouses={receiving} defaultWarehouseId={options.data.default_warehouse_id ?? null} />
        )
      ) : (
        <>
          {loadError ? (
            <ErrorState error={loadError} onRetry={() => void options.refetch()} />
          ) : options.isLoading ? (
            <Loading testId="dispatch-loading" />
          ) : (
            <Card className="p-4 sm:p-[18px]">
              <form
                data-testid="dispatch-form"
                className="grid gap-3 sm:grid-cols-2"
                onSubmit={(e: FormEvent) => {
                  e.preventDefault()
                  if (ready) setConfirming(true)
                }}
              >
                <h2 className="font-semibold sm:col-span-2">{t('supply.sendFormTitle')}</h2>
                {select(
                  'linkId',
                  'dispatch-link',
                  t('supply.link'),
                  live.map((l) => ({ id: l.id, label: l.partner.display_name })),
                  <div data-testid="dispatch-no-link">
                    <Notice
                      variant="info"
                      title={t('supply.noLiveLink')}
                      action={
                        <Link to="/ops/supply-links" data-testid="dispatch-open-links" className="font-semibold underline" style={{ color: 'var(--primary-ink)' }}>
                          {t('supply.openLinks')}
                        </Link>
                      }
                    />
                  </div>,
                )}
                {select('lotId', 'dispatch-lot', t('supply.lot'), lots.map((l) => ({ id: l.id, label: l.code })), why('dispatch-no-lots', t('supply.noLots')))}
                {select(
                  'warehouseId',
                  'dispatch-warehouse',
                  t('supply.warehouse'),
                  warehouses.map((w) => ({ id: w.id, label: w.name })),
                  receiving.length > 0 && !stock.error && !stock.isLoading && (
                    why('dispatch-no-free-stock', input.lotId ? t('supply.lotNoFreeStock') : t('supply.noFreeStock'))
                  ),
                )}
                {input.lotId !== '' && (
                  // Display only: the API still refuses a quantity above what is free.
                  <div data-testid="dispatch-stock" className="flex flex-col gap-1 sm:col-span-2">
                    <p className="type-note" style={{ color: 'var(--ink-2)' }}>
                      {t('supply.stockTitle')}
                    </p>
                    {stock.error ? (
                      <ErrorState error={stock.error} />
                    ) : stock.isLoading ? (
                      <Loading testId="dispatch-stock-loading" />
                    ) : !stock.data?.length ? (
                      <p className="type-note">{t('supply.noStock')}</p>
                    ) : (
                      <ul className="flex flex-col gap-0.5">
                        {stock.data.map((row) => (
                          <li key={row.warehouse_id} data-testid="dispatch-stock-row" className="type-note tabular">
                            <b>{warehouseName(row.warehouse_id)}</b>
                            {': '}
                            {t('supply.stockRow', {
                              available: formatKg(Number(row.available)),
                              level: formatKg(Number(row.level)),
                              reserved: formatKg(Number(row.reserved)),
                            })}
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                )}
                <FormField label={t('supply.quantity')} id="dispatch-quantity" error={fieldError('dispatch-quantity')} errorTestId="dispatch-quantity-error">
                  <input
                    id="dispatch-quantity"
                    data-testid="dispatch-quantity"
                    inputMode="decimal"
                    value={input.quantity}
                    onChange={set('quantity')}
                    className="w-full"
                    style={CONTROL}
                    autoComplete="off"
                  />
                </FormField>
                {dispatch.error && refused.general != null ? (
                  <div data-testid="dispatch-error" className="sm:col-span-2">
                    <ErrorState error={refused.general} />
                  </div>
                ) : dispatch.isSuccess ? (
                  <div data-testid="dispatch-sent" className="sm:col-span-2">
                    <Notice variant="success" title={t('supply.sent')} />
                  </div>
                ) : null}
                <div className="flex flex-col gap-1.5 sm:col-span-2">
                  <Button type="submit" data-testid="dispatch-send" className="w-fit" disabled={!ready || dispatch.isPending}>
                    {dispatch.isPending ? t('supply.sending') : t('supply.send')}
                  </Button>
                  {!ready && why('dispatch-send-reason', t('supply.sendNeeds'))}
                </div>
              </form>
            </Card>
          )}

          <h2 className="font-semibold">{t('supply.transfersTitle')}</h2>
          {transfers.error ? (
            <ErrorState error={transfers.error} onRetry={() => void transfers.refetch()} />
          ) : transfers.isLoading ? (
            <Loading testId="supply-transfers-loading" />
          ) : !transfers.data?.length ? (
            <EmptyState title={t('supply.noTransfersTitle')} detail={t('supply.noTransfersDetail')} />
          ) : (
            <ul className="flex flex-col gap-2">
              {transfers.data.map((tr) => (
                <li key={tr.id} data-testid="supply-transfer-row">
                  <Card className="flex flex-col gap-1 p-4 sm:p-[18px]">
                    <p className="font-semibold">
                      {tr.from_lot.code} → {tr.partner.display_name}
                    </p>
                    <p className="type-note tabular" style={{ color: 'var(--ink-2)' }}>
                      {formatKg(Number(tr.quantity))} · {t(`supply.status.${tr.status}`)} · {formatTimestamp(tr.dispatched_at)}
                      {tr.received_quantity !== null && ` · ${t('supply.received', { quantity: formatKg(Number(tr.received_quantity)) })}`}
                    </p>
                  </Card>
                </li>
              ))}
            </ul>
          )}
        </>
      )}

      {confirming && (
        <ConfirmDialog
          title={t('supply.sendTitle')}
          detail={t('supply.sendDetail', {
            quantity: input.quantity,
            lot: options.data?.lots.find((l) => l.id === input.lotId)?.code ?? '',
            partner: live.find((l) => l.id === input.linkId)?.partner.display_name ?? '',
          })}
          confirmLabel={t('supply.send')}
          cancelLabel={t('supply.cancel')}
          confirming={dispatch.isPending}
          confirmDisabled={!ready}
          onConfirm={confirm}
          onCancel={() => setConfirming(false)}
        />
      )}
    </section>
  )
}

/** The input each API key belongs to. */
const DISPATCH_INPUT: Record<string, string> = { link_id: 'dispatch-link', warehouse_id: 'dispatch-warehouse', quantity: 'dispatch-quantity' }

function WarehouseSetup({ canCreate }: { canCreate: boolean }) {
  const { t } = useTranslation()
  const create = useCreateWarehouse()
  const [name, setName] = useState('')
  const submitting = useRef(false)
  const refused = fieldErrorsOf(create.error, ['name', 'slug'])
  const error = refused.fields.slug ? t('supply.warehouseTaken')
    : refused.fields.name ? errorText(refused.fields.name, t) : undefined

  if (!canCreate) return (
    <div data-testid="dispatch-no-warehouses">
      <Notice variant="info" title={t('supply.noWarehouses')} />
    </div>
  )

  return (
    <Card className="p-4 sm:p-[18px]">
      <form
        data-testid="warehouse-setup"
        className="flex flex-col gap-3"
        onSubmit={(e) => {
          e.preventDefault()
          if (submitting.current || !name.trim()) return
          submitting.current = true
          create.mutate(name.trim(), { onSettled: () => { submitting.current = false } })
        }}
      >
        <h2 className="font-semibold">{t('supply.setupWarehouse')}</h2>
        <FormField label={t('supply.warehouseName')} id="warehouse-name" hint={t('supply.warehouseHint')} error={error} errorTestId="warehouse-name-error">
          <input
            id="warehouse-name"
            data-testid="warehouse-name"
            className="w-full"
            style={CONTROL}
            value={name}
            maxLength={150}
            disabled={create.isPending}
            onChange={(e) => {
              setName(e.target.value)
              if (create.error) create.reset()
            }}
          />
        </FormField>
        {refused.general != null && <ErrorState error={refused.general} />}
        <Button type="submit" data-testid="warehouse-create" className="w-fit" disabled={!name.trim() || create.isPending}>
          {t('supply.createWarehouse')}
        </Button>
      </form>
    </Card>
  )
}
