import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { z } from 'zod'
import { zodResolver } from '@hookform/resolvers/zod'
import { QueuedForm } from '@/app/OfflineStatus'
import { useQueuedForm } from '@/lib/useQueuedForm'
import { FormDraftStatus } from '@/components/FormDraftStatus'
import { usePersistentForm } from '@/lib/usePersistentForm'

import { fieldErrorsOf } from '@/lib/apiError'
import { HarvestException, type HarvestConfirmation } from './HarvestException'
import { exceedsLimit } from './harvestLimit'
import { errorText } from '@/lib/errors'
import { useFieldErrors } from '@/lib/useFieldErrors'
import { validateEdit, type CropMeasure, type EditableTable, type EditValues } from '@/features/officer/officerEdit'
import type { Enums } from '@/lib/enums'

export interface EditField {
  name: string
  label: string
  type?: 'text' | 'number' | 'date'
  required?: boolean
  step?: string
  options?: ReadonlyArray<{ value: string; label: string }>
}

export function OfficerEditDialog({
  table,
  recordId,
  title,
  fields,
  initialValues,
  measure,
  measureByCrop,
  harvestLimit,
  version,
  pending,
  error,
  onSave,
  onComplete,
  onCancel,
}: {
  table: EditableTable
  recordId?: string
  title: string
  fields: EditField[]
  initialValues: EditValues
  measure?: Enums['crop_measure']
  harvestLimit?: number | null
  measureByCrop?: Readonly<Record<string, CropMeasure>>
  /** The record's captured_at: a draft typed against an older one is discarded. */
  version?: string | null
  pending: boolean
  error: Error | null
  onSave: (values: EditValues, clientRef: string) => Promise<unknown> | void
  onComplete?: () => void
  onCancel: () => void
}) {
  // Labels and titles are translation keys; option labels may be DB names.
  const { t } = useTranslation()
  const draft = usePersistentForm<EditValues>('officer-edit', `${table}:${recordId ?? title}`, initialValues, zodResolver(editSchema), { version })
  const queued = useQueuedForm(draft.clientRef)
  const values = draft.values
  const [confirmation, setConfirmation] = useState<HarvestConfirmation>()
  const [submittedKg, setSubmittedKg] = useState('')
  const unusual = table === 'harvest_report' && (exceedsLimit(values.quantity_kg, harvestLimit)
    || (submittedKg === values.quantity_kg && !!fieldErrorsOf(error, ['exception_reason']).fields.exception_reason))
  const needsConfirmation = unusual && !(confirmation?.confirmed && confirmation.reason.trim())
  const [sharedContact, setSharedContact] = useState('')
  const [validationError, setValidationError] = useState<string | null>(null)
  const activeMeasure = table === 'crop_cycle'
    ? measureByCrop?.[values.crop_id ?? ''] ?? measure
    : measure
  // Only a crop cycle chooses between measures; a plot's area_ha is plain.
  const visibleFields = fields.filter((field) =>
    table !== 'crop_cycle'
    || !MEASURE_FIELDS.some((name) => name === field.name) || field.name === activeMeasure || (activeMeasure === 'area' && field.name === 'area_ha'),
  )

  // A refusal naming a field lands under it; anything else stays in the message below the fields.
  const refusal = useFieldErrors(error, draft.setError, visibleFields.map((field) => field.name), (name) => `edit-${name}`)
  const fieldError = (name: string) => draft.formState.errors[name]?.message

  const submit = async (event: React.FormEvent) => {
    event.preventDefault()
    if (!draft.ready || queued || pending || needsConfirmation) return
    const nextError = validateEdit(table, values, activeMeasure)
    if (nextError) {
      setValidationError(nextError)
      return
    }
    setValidationError(null)
    try {
      const acknowledged = table === 'person' && values.phone && values.phone === sharedContact
      if (table === 'harvest_report') setSubmittedKg(values.quantity_kg)
      await onSave({
        ...values,
        ...(acknowledged && { shared_phone_acknowledged: 'yes' }),
        ...(unusual && confirmation && { exception_reason: confirmation.reason.trim() }),
      }, draft.clientRef)
      await draft.finish()
      onComplete?.()
    } catch {
      // The mutation supplies its database error as the `error` prop.
    }
  }

  return (
    <div className="fixed inset-0 z-40 flex items-end justify-center p-4 pb-[max(1rem,env(safe-area-inset-bottom))] sm:items-center" style={{ background: 'rgba(18, 31, 42, .42)' }}>
      <form
        role="dialog"
        aria-modal="true"
        aria-label={t(title)}
        data-testid="officer-edit-dialog"
        noValidate
        onSubmit={submit}
        className="flex max-h-[90dvh] w-full max-w-lg flex-col gap-4 overflow-y-auto p-5"
        style={{
          border: '1px solid var(--rule)',
          borderRadius: 'var(--radius-card)',
          background: 'var(--paper)',
          boxShadow: '0 18px 50px rgba(18, 31, 42, .22)',
        }}
      >
        <h2 style={{ fontSize: 18, fontWeight: 700 }}>{t(title)}</h2>
        {queued ? <QueuedForm clientRef={draft.clientRef} /> : <FormDraftStatus dirty={draft.dirty} storageError={draft.storageError} />}
        {!queued && visibleFields.map((field) => (
          <label key={field.name} className="flex flex-col gap-1.5" style={{ fontSize: 13, fontWeight: 600 }}>
            {t(field.label)}
            {field.options ? (
              <select
                id={`edit-${field.name}`}
                data-testid={`edit-${field.name}`}
                value={values?.[field.name] ?? ''}
                onChange={(event) => draft.field(field.name)[1](event.target.value)}
                disabled={pending}
                style={inputStyle}
              >
                {field.options.map((option) => (
                  <option key={option.value} value={option.value}>{t(option.label, { defaultValue: option.label, nsSeparator: false })}</option>
                ))}
              </select>
            ) : (
              <input
                id={`edit-${field.name}`}
                data-testid={`edit-${field.name}`}
                aria-invalid={fieldError(field.name) ? true : undefined}
                type={field.type ?? 'text'}
                value={values?.[field.name] ?? ''}
                required={field.required}
                step={field.step}
                onChange={(event) => {
                  if (field.name === 'quantity_kg') setConfirmation(undefined)
                  draft.field(field.name)[1](event.target.value)
                }}
                disabled={pending}
                style={inputStyle}
              />
            )}
            {fieldError(field.name) && (
              <span data-testid={`edit-${field.name}-error`} style={{ color: 'var(--flag-ink)', fontSize: 13 }}>
                {fieldError(field.name)}
              </span>
            )}
          </label>
        ))}
        {!queued && unusual && <HarvestException value={confirmation} onChange={setConfirmation} pending={pending} />}
        {!queued && table === 'person' && values.phone && values.phone !== initialValues.phone && (
          <label className="flex min-h-12 items-center gap-3">
            <input type="checkbox" className="size-5 shrink-0" disabled={pending}
              checked={sharedContact === values.phone} onChange={event => setSharedContact(event.target.checked ? values.phone : '')} />
            {t('register.sharedConfirm')}
          </label>
        )}
        {!queued && (validationError || refusal != null) && (
          <p role="alert" data-testid="officer-edit-error" style={{ color: 'var(--flag-ink)', fontSize: 13 }}>
            {refusal != null ? errorText(refusal, t) : validationError}
          </p>
        )}
        <div className="flex flex-wrap justify-end gap-2.5">
          <button type="button" data-testid="officer-edit-cancel" onClick={onCancel} disabled={pending} style={secondaryStyle}>
            {t('officerEdit.cancel')}
          </button>
          {!queued && <button type="submit" data-testid="officer-edit-save" disabled={!draft.ready || pending || needsConfirmation} style={primaryStyle}>
            {pending ? t('officerEdit.saving') : t('officerEdit.save')}
          </button>}
        </div>
      </form>
    </div>
  )
}

const editSchema = z.record(z.string(), z.string())

const MEASURE_FIELDS = ['area_ha', 'tree_count', 'unit_count'] as const

const inputStyle: React.CSSProperties = {
  minHeight: 48,
  width: '100%',
  border: '1.5px solid var(--rule-2)',
  borderRadius: 'var(--radius-control)',
  background: 'var(--paper)',
  padding: '12px 14px',
  font: 'inherit',
  fontSize: 16,
  color: 'var(--ink)',
}

const primaryStyle: React.CSSProperties = {
  minHeight: 48,
  border: 0,
  borderRadius: 'var(--radius-control)',
  background: 'var(--primary)',
  padding: '0 18px',
  color: '#fff',
  fontWeight: 600,
}

const secondaryStyle: React.CSSProperties = {
  ...primaryStyle,
  border: '1px solid var(--rule-2)',
  background: 'var(--paper)',
  color: 'var(--ink)',
}
