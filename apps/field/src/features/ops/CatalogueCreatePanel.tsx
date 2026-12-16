import { useRef, useState, type ReactNode } from 'react'
import { z } from 'zod'
import { zodResolver } from '@hookform/resolvers/zod'
import { Notice } from '@sayla/ui/components/notice'
import { useTranslation } from 'react-i18next'

import { useSession } from '@/app/session'
import { ErrorState } from '@/components/ErrorState'
import { FormDraftStatus } from '@/components/FormDraftStatus'
import { FormField as Field } from '@/components/FormField'
import { CONTROL } from '@/components/controlStyles'
import { Button } from '@/components/ui/button'
import { Select, SelectContent, SelectItem, SelectTrigger } from '@/components/ui/select'
import type { EquipmentItem } from '@/features/farmer/useEquipment'
import type { LoanItem } from '@/features/farmer/useResources'
import type { ResourceKind } from '@/features/farmer/resourceKind'
import {
  useCreateEquipment,
  useCreateLoanProduct,
  useEquipmentCategories,
} from '@/features/ops/useCatalogue'
import { amountToMinor, minorToAmount } from '@/features/ops/surveys/figures'
import { useCurrencies } from '@/features/ops/surveys/useSurveyAdmin'
import { firstFailure } from '@/lib/apiError'
import { finishDraftWhenSaved } from '@/lib/drafts'
import { useFieldErrors } from '@/lib/useFieldErrors'
import { usePersistentForm } from '@/lib/usePersistentForm'

/**
 * Add or edit equipment or a loan listing, by the tab that is open.
 *
 * What is checked here is only what a form owns: a required box is not empty,
 * a number is a number (`Number('12,5')` is NaN and would be sent as null,
 * dropping what was typed). Everything else — offered to rent or buy, a range
 * that runs forwards, a unique code — is the database's, and its message is
 * shown.
 */
export function CatalogueCreatePanel({ kind, onClose, listing }: { kind: ResourceKind; onClose: () => void; listing?: EquipmentItem | LoanItem }) {
  const { t } = useTranslation()
  const session = useSession()
  const projectId = session.data?.memberships.find((m) => m.role === 'ops' || m.role === 'admin')?.project_id

  return (
    <section
      id="catalogue-create-panel"
      data-testid="catalogue-create-panel"
      className="flex w-full flex-col gap-3 p-4 sm:p-[18px]"
      style={{ border: '1px solid var(--rule)', borderRadius: 'var(--radius-card)', background: 'var(--paper)' }}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="type-section" style={{ color: 'var(--ink-3)' }}>{listing ? t('catalogue.edit', { name: listing.name }) : t(`catalogue.createTitle.${kind}`)}</h2>
        <Button type="button" data-testid="catalogue-create-close" variant="ghost" size="sm" onClick={onClose}>
          {t('common.close')}
        </Button>
      </div>
      {kind === 'equipment'
        ? <EquipmentForm projectId={projectId} listing={listing && 'category' in listing ? listing : undefined} onClose={onClose} />
        : <LoanForm projectId={projectId} listing={listing && 'indicative_min' in listing ? listing : undefined} onClose={onClose} />}
    </section>
  )
}

/** Required text. Returns an i18n key, or undefined when fine. */
const textError = (value: string) => (value.trim() === '' ? 'catalogue.required' : undefined)

/** A number's shape only. Blank is fine unless required. */
function numberError(value: string, required = false): string | undefined {
  const text = value.trim()
  if (text === '') return required ? 'catalogue.required' : undefined
  return Number.isFinite(Number(text)) ? undefined : 'catalogue.notANumber'
}

const textOrNull = (value: string) => (value.trim() === '' ? null : value.trim())

const equipmentSchema = z.object({
  code: z.string(), nameEn: z.string(), nameSw: z.string(), categoryId: z.string(),
  power: z.string(), hours: z.string(), days: z.string(),
  canRent: z.string(), canBuy: z.string(), price: z.string(), rent: z.string(),
})
const EQUIPMENT_DEFAULTS = {
  code: '', nameEn: '', nameSw: '', categoryId: '', power: '', hours: '', days: '',
  canRent: 'false', canBuy: 'true', price: '', rent: '',
}

function EquipmentForm({ projectId, listing, onClose }: { projectId: string | undefined; listing?: EquipmentItem; onClose: () => void }) {
  const { t } = useTranslation()
  const create = useCreateEquipment(listing)
  const categories = useEquipmentCategories()
  const currencyQuery = useCurrencies()
  const currencies = currencyQuery.data ?? []
  const currency = listing
    ? currencies.find(c => c.id === (listing.currency_id ?? listing.indicative_price?.currency_id ?? listing.indicative_rent_per_day?.currency_id))
    : currencies.find(c => c.asset_type.toLowerCase() === 'tzs') ?? currencies.find(c => c.default_currency) ?? currencies[0]
  /** Integer minor units of the currency, by string maths; null when blank or not an amount. */
  const minor = (text: string) => (text.trim() === '' ? null : amountToMinor(text.trim(), currency?.decimals ?? 0))
  const priceError = (text: string) =>
    numberError(text) ?? (text.trim() !== '' && minor(text) === null ? 'catalogue.notANumber' : undefined)
  const defaults = listing ? {
    code: listing.code, nameEn: listing.name_en, nameSw: listing.name_sw, categoryId: listing.category.id,
    power: listing.rated_power_kw?.toString() ?? '', hours: listing.typical_hours_per_day?.toString() ?? '',
    days: listing.typical_days_per_week?.toString() ?? '', canRent: String(listing.can_rent), canBuy: String(listing.can_buy),
    price: listing.indicative_price ? minorToAmount(listing.indicative_price.minor, listing.indicative_price.decimals) : '',
    rent: listing.indicative_rent_per_day ? minorToAmount(listing.indicative_rent_per_day.minor, listing.indicative_rent_per_day.decimals) : '',
  } : EQUIPMENT_DEFAULTS
  const draft = usePersistentForm(listing ? 'catalogue-equipment-edit' : 'catalogue-equipment-create',
    listing?.id ?? projectId ?? 'project', defaults, zodResolver(equipmentSchema), { version: listing?.updated_at })
  const [code, setCode] = draft.field('code')
  const [nameEn, setNameEn] = draft.field('nameEn')
  const [nameSw, setNameSw] = draft.field('nameSw')
  const [categoryId, setCategoryId] = draft.field('categoryId')
  const [power, setPower] = draft.field('power')
  const [hours, setHours] = draft.field('hours')
  const [days, setDays] = draft.field('days')
  const [canRent, setCanRent] = draft.field('canRent')
  const [canBuy, setCanBuy] = draft.field('canBuy')
  const [price, setPrice] = draft.field('price')
  const [rent, setRent] = draft.field('rent')
  const [touched, setTouched] = useState(false)
  const inFlight = useRef(false)
  const finish = async () => {
    await draft.finish()
    if (listing) onClose()
  }

  const errors = {
    code: textError(code),
    'name-en': textError(nameEn),
    'name-sw': textError(nameSw),
    category: categoryId === '' ? 'catalogue.required' : undefined,
    power: numberError(power),
    hours: numberError(hours),
    days: numberError(days),
    'buy-price': priceError(price),
    'rent-price': priceError(rent),
  }
  // The API's refusal of a field, as written, under that field; the form's own check wins while it fails.
  const refusal = useFieldErrors(create.error, draft.setError, (key) => EQUIPMENT_FIELD[key], (field) => `catalogue-${EQUIPMENT_INPUT[field]}`)
  const shown = (key: keyof typeof errors) =>
    (touched && errors[key] ? t(errors[key]!) : undefined) ?? serverError(draft.formState.errors, EQUIPMENT_INPUT, key)

  const submit = () => {
    if (inFlight.current || create.isPending || !draft.ready) return
    setTouched(true)
    if (Object.values(errors).some(Boolean) || !currency) return

    inFlight.current = true
    // Figures go as the decimal text typed, money as integer minor units: no floats.
    void finishDraftWhenSaved(create.mutateAsync({
      id: listing?.id ?? draft.clientRef,
      category_id: categoryId,
      code: code.trim(),
      name_en: nameEn.trim(),
      name_sw: nameSw.trim(),
      rated_power_kw: textOrNull(power),
      typical_hours_per_day: textOrNull(hours),
      typical_days_per_week: textOrNull(days),
      can_rent: canRent === 'true',
      can_buy: canBuy === 'true',
      indicative_price_minor: minor(price),
      indicative_rent_per_day_minor: minor(rent),
      currency_id: currency.id,
    }), finish).finally(() => { inFlight.current = false })
  }

  const input = (id: keyof typeof errors, value: string, set: (v: string) => void, numeric = false) => (
    <input
      id={`catalogue-${id}`}
      data-testid={`catalogue-${id}`}
      inputMode={numeric ? 'decimal' : undefined}
      value={value}
      onChange={(e) => set(e.target.value)}
      className="w-full"
      style={CONTROL}
    />
  )

  return (
    <CreateForm editing={!!listing} onSubmit={submit} loadFailure={firstFailure([categories, currencyQuery])} dirty={draft.dirty} storageError={draft.storageError} create={create} refusal={refusal} saved={create.isSuccess && !draft.dirty && t('catalogue.equipmentCreated')} onRetry={() => void finishDraftWhenSaved(create.mutateAsync(create.variables!), finish)} ready={draft.ready && Boolean(currency) && (!listing || draft.dirty)}>
      <Field label={t('catalogue.code')} id="catalogue-code" error={shown('code')} errorTestId="catalogue-code-error">
        {input('code', code, setCode)}
      </Field>
      <Field label={t('catalogue.nameEn')} id="catalogue-name-en" error={shown('name-en')} errorTestId="catalogue-name-en-error">
        {input('name-en', nameEn, setNameEn)}
      </Field>
      <Field label={t('catalogue.nameSw')} id="catalogue-name-sw" error={shown('name-sw')} errorTestId="catalogue-name-sw-error">
        {input('name-sw', nameSw, setNameSw)}
      </Field>
      <Field label={t('catalogue.colCategory')} id="catalogue-category" error={shown('category')} errorTestId="catalogue-category-error">
        <Select value={categoryId} onValueChange={(value) => setCategoryId(value ?? '')}>
          <SelectTrigger id="catalogue-category" data-testid="catalogue-category" className="w-full">
            {categories.data?.find((c) => c.id === categoryId)?.name ?? t('catalogue.chooseCategory')}
          </SelectTrigger>
          <SelectContent>
            {(categories.data ?? []).map((c) => <SelectItem key={c.id} value={c.id}>{c.name}</SelectItem>)}
          </SelectContent>
        </Select>
      </Field>
      <Field label={t('catalogue.colPower')} id="catalogue-power" error={shown('power')} errorTestId="catalogue-power-error">
        {input('power', power, setPower, true)}
      </Field>
      <Field label={t('catalogue.colHours')} id="catalogue-hours" error={shown('hours')} errorTestId="catalogue-hours-error">
        {input('hours', hours, setHours, true)}
      </Field>
      <Field label={t('catalogue.colDays')} id="catalogue-days" error={shown('days')} errorTestId="catalogue-days-error">
        {input('days', days, setDays, true)}
      </Field>
      <fieldset className="flex min-w-0 flex-col gap-1.5">
        <legend style={{ fontSize: 13, fontWeight: 600, color: 'var(--ink-2)' }}>{t('catalogue.colOffered')}</legend>
        <div className="flex flex-wrap gap-4" style={{ minHeight: 44, alignItems: 'center' }}>
          <Check testId="catalogue-can-rent" label={t('resources.offered.rent')} checked={canRent === 'true'} onChange={(on) => setCanRent(String(on))} />
          <Check testId="catalogue-can-buy" label={t('resources.offered.buy')} checked={canBuy === 'true'} onChange={(on) => setCanBuy(String(on))} />
        </div>
      </fieldset>
      <Field label={t('catalogue.priceInput', { currency: currency?.asset_type.toUpperCase() ?? '—' })} id="catalogue-buy-price" error={shown('buy-price')} errorTestId="catalogue-buy-price-error">
        {input('buy-price', price, setPrice, true)}
      </Field>
      <Field label={t('catalogue.rentInput', { currency: currency?.asset_type.toUpperCase() ?? '—' })} id="catalogue-rent-price" error={shown('rent-price')} errorTestId="catalogue-rent-price-error">
        {input('rent-price', rent, setRent, true)}
      </Field>
    </CreateForm>
  )
}

const loanSchema = z.object({
  code: z.string(), nameEn: z.string(), nameSw: z.string(),
  descriptionEn: z.string(), descriptionSw: z.string(), min: z.string(), max: z.string(),
})
const LOAN_DEFAULTS = { code: '', nameEn: '', nameSw: '', descriptionEn: '', descriptionSw: '', min: '', max: '' }

/**
 * A loan LISTING: a name, a description and an indicative range — and
 * deliberately nothing else. Research item C is open, so no interest,
 * deposit, term or repayment field exists to fill in.
 */
function LoanForm({ projectId, listing, onClose }: { projectId: string | undefined; listing?: LoanItem; onClose: () => void }) {
  const { t } = useTranslation()
  const create = useCreateLoanProduct(listing)
  const currencyQuery = useCurrencies()
  const currencies = currencyQuery.data ?? []
  const currency = listing
    ? currencies.find(c => c.id === (listing.indicative_min.currency_id))
    : currencies.find(c => c.asset_type.toLowerCase() === 'tzs') ?? currencies.find(c => c.default_currency) ?? currencies[0]
  const minor = (text: string) => amountToMinor(text.trim(), currency?.decimals ?? 0)
  const amountError = (text: string) =>
    numberError(text, true) ?? (minor(text) === null ? 'catalogue.notANumber' : undefined)
  const defaults = listing ? {
    code: listing.code, nameEn: listing.name_en, nameSw: listing.name_sw,
    descriptionEn: listing.description_en ?? '', descriptionSw: listing.description_sw ?? '',
    min: minorToAmount(listing.indicative_min.minor, listing.indicative_min.decimals),
    max: minorToAmount(listing.indicative_max.minor, listing.indicative_max.decimals),
  } : LOAN_DEFAULTS
  const draft = usePersistentForm(listing ? 'catalogue-loan-edit' : 'catalogue-loan-create',
    listing?.id ?? projectId ?? 'project', defaults, zodResolver(loanSchema), { version: listing?.updated_at })
  const [code, setCode] = draft.field('code')
  const [nameEn, setNameEn] = draft.field('nameEn')
  const [nameSw, setNameSw] = draft.field('nameSw')
  const [descriptionEn, setDescriptionEn] = draft.field('descriptionEn')
  const [descriptionSw, setDescriptionSw] = draft.field('descriptionSw')
  const [min, setMin] = draft.field('min')
  const [max, setMax] = draft.field('max')
  const [touched, setTouched] = useState(false)
  const inFlight = useRef(false)
  const finish = async () => {
    await draft.finish()
    if (listing) onClose()
  }

  const errors = {
    code: textError(code),
    'name-en': textError(nameEn),
    'name-sw': textError(nameSw),
    min: amountError(min),
    max: amountError(max),
  }
  const refusal = useFieldErrors(create.error, draft.setError, (key) => LOAN_FIELD[key], (field) => `catalogue-${LOAN_INPUT[field]}`)
  const server = (key: string) => serverError(draft.formState.errors, LOAN_INPUT, key)
  const shown = (key: keyof typeof errors) => (touched && errors[key] ? t(errors[key]!) : undefined) ?? server(key)

  const submit = () => {
    if (inFlight.current || create.isPending || !draft.ready) return
    setTouched(true)
    if (Object.values(errors).some(Boolean) || !currency) return

    inFlight.current = true
    // Amounts as integer minor units by string maths: no floats. The range rule is the API's.
    void finishDraftWhenSaved(create.mutateAsync({
      id: listing?.id ?? draft.clientRef,
      code: code.trim(),
      name_en: nameEn.trim(),
      name_sw: nameSw.trim(),
      description_en: textOrNull(descriptionEn),
      description_sw: textOrNull(descriptionSw),
      indicative_min_minor: minor(min)!,
      indicative_max_minor: minor(max)!,
      currency_id: currency.id,
    }), finish).finally(() => { inFlight.current = false })
  }

  const input = (id: string, value: string, set: (v: string) => void, numeric = false) => (
    <input
      id={`catalogue-${id}`}
      data-testid={`catalogue-${id}`}
      inputMode={numeric ? 'decimal' : undefined}
      value={value}
      onChange={(e) => set(e.target.value)}
      className="w-full"
      style={CONTROL}
    />
  )

  return (
    <CreateForm editing={!!listing} onSubmit={submit} loadFailure={firstFailure([currencyQuery])} dirty={draft.dirty} storageError={draft.storageError} create={create} refusal={refusal} saved={create.isSuccess && !draft.dirty && t('catalogue.loanCreated')}
      onRetry={() => void finishDraftWhenSaved(create.mutateAsync(create.variables!), finish)}
      ready={draft.ready && Boolean(currency) && (!listing || draft.dirty)} note={t('resources.loanNote')}
    >
      <Field label={t('catalogue.code')} id="catalogue-code" error={shown('code')} errorTestId="catalogue-code-error">
        {input('code', code, setCode)}
      </Field>
      <Field label={t('catalogue.nameEn')} id="catalogue-name-en" error={shown('name-en')} errorTestId="catalogue-name-en-error">
        {input('name-en', nameEn, setNameEn)}
      </Field>
      <Field label={t('catalogue.nameSw')} id="catalogue-name-sw" error={shown('name-sw')} errorTestId="catalogue-name-sw-error">
        {input('name-sw', nameSw, setNameSw)}
      </Field>
      <Field label={t('catalogue.descriptionEn')} id="catalogue-description-en" error={server('description-en')} errorTestId="catalogue-description-en-error">
        {input('description-en', descriptionEn, setDescriptionEn)}
      </Field>
      <Field label={t('catalogue.descriptionSw')} id="catalogue-description-sw" error={server('description-sw')} errorTestId="catalogue-description-sw-error">
        {input('description-sw', descriptionSw, setDescriptionSw)}
      </Field>
      <Field label={t('catalogue.minInput', { currency: currency?.asset_type.toUpperCase() ?? '—' })} id="catalogue-min" error={shown('min')} errorTestId="catalogue-min-error">
        {input('min', min, setMin, true)}
      </Field>
      <Field label={t('catalogue.maxInput', { currency: currency?.asset_type.toUpperCase() ?? '—' })} id="catalogue-max" error={shown('max')} errorTestId="catalogue-max-error">
        {input('max', max, setMax, true)}
      </Field>
    </CreateForm>
  )
}

/** The form frame both kinds share: grid, draft status, error, submit. */
function CreateForm({
  editing,
  onSubmit,
  loadFailure,
  dirty,
  storageError,
  ready,
  create,
  refusal,
  saved,
  onRetry,
  note,
  children,
}: {
  editing: boolean
  onSubmit: () => void
  /** A read the form needs (categories, currency) that failed: without it "Add" stays disabled, so say why. */
  loadFailure: { error: unknown; retry: () => void }
  dirty: boolean
  storageError: boolean
  ready: boolean
  create: { isPending: boolean; isError: boolean }
  /** What the general error Notice still has to say once refused fields show their own (null: nothing). */
  refusal: unknown
  /** The success Notice's title, while the saved form is untouched. */
  saved: string | false
  /** Re-sends the save that failed, unchanged: same id, same body. */
  onRetry: () => void
  note?: string
  children: ReactNode
}) {
  const { t } = useTranslation()
  return (
    <form
      className="flex flex-col gap-3"
      noValidate
      onSubmit={(e) => {
        e.preventDefault()
        onSubmit()
      }}
    >
      <FormDraftStatus dirty={dirty} storageError={storageError} />
      {loadFailure.error != null && (
        <div data-testid="catalogue-options-error">
          <ErrorState error={loadFailure.error} onRetry={loadFailure.retry} />
        </div>
      )}
      {note && <p className="type-note" style={{ color: 'var(--ink-2)', textWrap: 'pretty' }}>{note}</p>}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-4">{children}</div>
      <p className="type-note" style={{ color: 'var(--ink-3)' }}>{t('catalogue.indicativeNote')}</p>
      {create.isError && refusal != null && (
        <div data-testid="catalogue-create-error">
          <ErrorState error={refusal} onRetry={onRetry} />
        </div>
      )}
      {saved && (
        <div data-testid="catalogue-saved">
          <Notice variant="success" title={saved} />
        </div>
      )}
      <Button type="submit" data-testid="catalogue-create-submit" disabled={!ready || create.isPending} className="w-fit">
        {editing ? t(create.isPending ? 'officerEdit.saving' : 'officerEdit.save')
          : t(create.isPending ? 'catalogue.adding' : 'catalogue.addSubmit')}
      </Button>
    </form>
  )
}

/** The form field each API key belongs to, and that field's input (`catalogue-<input>`). */
const EQUIPMENT_FIELD: Record<string, keyof typeof EQUIPMENT_DEFAULTS> = {
  code: 'code', name_en: 'nameEn', name_sw: 'nameSw', category_id: 'categoryId', rated_power_kw: 'power',
  typical_hours_per_day: 'hours', typical_days_per_week: 'days', indicative_price_minor: 'price',
  indicative_rent_per_day_minor: 'rent',
}
const EQUIPMENT_INPUT: Record<string, string> = {
  code: 'code', nameEn: 'name-en', nameSw: 'name-sw', categoryId: 'category', power: 'power', hours: 'hours',
  days: 'days', price: 'buy-price', rent: 'rent-price',
}
const LOAN_FIELD: Record<string, keyof typeof LOAN_DEFAULTS> = {
  code: 'code', name_en: 'nameEn', name_sw: 'nameSw', description_en: 'descriptionEn', description_sw: 'descriptionSw',
  indicative_min_minor: 'min', indicative_max_minor: 'max',
}
const LOAN_INPUT: Record<string, string> = {
  code: 'code', nameEn: 'name-en', nameSw: 'name-sw', descriptionEn: 'description-en', descriptionSw: 'description-sw',
  min: 'min', max: 'max',
}

/** The API's text set on the form field whose input is `input`. */
function serverError(errors: Partial<Record<string, { message?: string }>>, inputs: Record<string, string>, input: string) {
  const field = Object.keys(inputs).find((name) => inputs[name] === input)
  return field ? errors[field]?.message : undefined
}

function Check({
  testId,
  label,
  checked,
  onChange,
}: {
  testId: string
  label: string
  checked: boolean
  onChange: (on: boolean) => void
}) {
  return (
    <label className="inline-flex items-center gap-2" style={{ fontSize: 15, color: 'var(--ink)' }}>
      <input
        type="checkbox"
        data-testid={testId}
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
        style={{ width: 20, height: 20, accentColor: '#1d70b7' }}
      />
      {label}
    </label>
  )
}
