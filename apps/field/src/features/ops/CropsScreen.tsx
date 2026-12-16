import { useMemo, useState } from 'react'
import { createColumnHelper } from '@tanstack/react-table'
import { Notice } from '@sayla/ui/components/notice'
import type { CropResource } from '@sayla/api-client/model'
import { useTranslation } from 'react-i18next'

import { DataTable } from '@/components/DataTable'
import { ErrorState } from '@/components/ErrorState'
import { FormField as Field } from '@/components/FormField'
import { PageHeader } from '@/components/PageHeader'
import { TableSurface } from '@/components/TableSurface'
import { CONTROL } from '@/components/controlStyles'
import { Loading } from '@/components/controls'
import { Button } from '@/components/ui/button'
import { Select, SelectContent, SelectItem, SelectTrigger } from '@/components/ui/select'
import { useAllCrops, useSaveCrop } from '@/features/ops/useCropAdmin'
import { fieldErrorsOf } from '@/lib/apiError'
import { errorText } from '@/lib/errors'
import type { Enums } from '@/lib/enums'

const MEASURES: Enums['crop_measure'][] = ['area', 'tree_count', 'unit_count']
const FIELDS = ['code', 'name_en', 'name_sw', 'measured_by', 'kg_per_tree_limit', 'kg_per_ha_limit'] as const
type Form = Record<(typeof FIELDS)[number], string>
const BLANK: Form = { code: '', name_en: '', name_sw: '', measured_by: 'area', kg_per_tree_limit: '', kg_per_ha_limit: '' }

/**
 * #2 — the crops a workspace grows: list, add, edit, deactivate. Crops feed registration, Record
 * demand and Buy harvest; names are translated in the database, so both are typed here.
 */
export function CropsScreen() {
  const { t } = useTranslation()
  const query = useAllCrops()
  const save = useSaveCrop()
  const toggle = useSaveCrop()
  // The crop being edited, 'new' for the add panel, or null when closed.
  const [editing, setEditing] = useState<CropResource | 'new' | null>(null)
  const [form, setForm] = useState<Form>(BLANK)
  const [saved, setSaved] = useState(false)

  const openPanel = (crop: CropResource | 'new') => {
    save.reset()
    setSaved(false)
    setEditing(crop)
    setForm(crop === 'new' ? BLANK : { code: crop.code, name_en: crop.name_en, name_sw: crop.name_sw, measured_by: crop.measured_by, kg_per_tree_limit: crop.kg_per_tree_limit ?? '', kg_per_ha_limit: crop.kg_per_ha_limit ?? '' })
  }

  const columns = useMemo(() => {
    const col = createColumnHelper<CropResource>()
    return [
      col.accessor('name_en', { header: t('cropAdmin.nameEn') }),
      col.accessor('name_sw', { header: t('cropAdmin.nameSw') }),
      col.accessor('code', { header: t('cropAdmin.code') }),
      col.accessor('measured_by', {
        header: t('cropAdmin.measuredBy'),
        cell: (c) => t(`cropAdmin.measure.${c.getValue()}`),
      }),
      col.accessor('is_active', {
        header: t('cropAdmin.status'),
        cell: (c) => <span data-testid="crop-status">{t(c.getValue() ? 'cropAdmin.active' : 'cropAdmin.inactive')}</span>,
      }),
      col.display({
        id: 'actions',
        header: () => <span className="sr-only">{t('cropAdmin.actions')}</span>,
        cell: (c) => (
          <span className="flex flex-wrap justify-end gap-2">
            <Button type="button" size="sm" variant="secondary" data-testid="crop-edit" onClick={() => openPanel(c.row.original)}>
              {t('cropAdmin.edit')}
            </Button>
            <Button
              type="button"
              size="sm"
              variant="ghost"
              data-testid="crop-toggle"
              disabled={toggle.isPending}
              onClick={() => toggle.mutate({ id: c.row.original.id, body: { is_active: !c.row.original.is_active } })}
            >
              {t(c.row.original.is_active ? 'cropAdmin.deactivate' : 'cropAdmin.reactivate')}
            </Button>
          </span>
        ),
      }),
    ]
    // openPanel only touches setters and the mutation's reset, both stable.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [t, toggle.isPending])

  const { fields, general } = fieldErrorsOf(save.error, FIELDS)
  const limit = form.measured_by === 'tree_count' ? 'kg_per_tree_limit' : form.measured_by === 'area' ? 'kg_per_ha_limit' : null
  const submit = (e: React.FormEvent) => {
    e.preventDefault()
    if (!editing) return
    const body = { measured_by: form.measured_by, code: form.code.trim(), name_en: form.name_en.trim(), name_sw: form.name_sw.trim(),
      ...(limit && form[limit].trim() !== (editing === 'new' ? '' : editing[limit] ?? '') && { [limit]: form[limit].trim() || null }),
    }
    save.mutate(editing === 'new' ? { body } : { id: editing.id, body }, {
      onSuccess: () => {
        setEditing(null)
        setSaved(true)
      },
    })
  }
  const input = (field: 'code' | 'name_en' | 'name_sw', testId: string) => (
    <Field label={t(`cropAdmin.${field === 'code' ? 'code' : field === 'name_en' ? 'nameEn' : 'nameSw'}`)} id={testId} error={fields[field] && errorText(fields[field], t)} errorTestId={`${testId}-error`}>
      <input
        id={testId}
        data-testid={testId}
        value={form[field]}
        onChange={(e) => setForm((f) => ({ ...f, [field]: e.target.value }))}
        className="w-full"
        style={CONTROL}
      />
    </Field>
  )

  if (query.error) return <ErrorState error={query.error} onRetry={() => void query.refetch()} />

  return (
    <section className="flex flex-col gap-4">
      <PageHeader
        title={t('cropAdmin.title')}
        description={t('cropAdmin.lead')}
        actions={
          <Button type="button" data-testid="crop-create-open" onClick={() => openPanel('new')}>
            {t('cropAdmin.add')}
          </Button>
        }
      />

      {editing && (
        <section
          data-testid="crop-panel"
          className="flex w-full flex-col gap-3 p-4 sm:p-[18px]"
          style={{ border: '1px solid var(--rule)', borderRadius: 'var(--radius-card)', background: 'var(--paper)' }}
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="type-section" style={{ color: 'var(--ink-3)' }}>
              {editing === 'new' ? t('cropAdmin.addTitle') : t('cropAdmin.editTitle', { crop: editing.name_en })}
            </h2>
            <Button type="button" data-testid="crop-close" variant="ghost" size="sm" onClick={() => setEditing(null)}>
              {t('common.close')}
            </Button>
          </div>
          <form onSubmit={submit} className="flex flex-col gap-3" noValidate>
            <div className="grid grid-cols-1 gap-3 md:grid-cols-4">
              {input('code', 'crop-code')}
              {input('name_en', 'crop-name-en')}
              {input('name_sw', 'crop-name-sw')}
              <Field label={t('cropAdmin.measuredBy')} id="crop-measured-by" hint={t('cropAdmin.measureHint')} error={fields.measured_by && errorText(fields.measured_by, t)} errorTestId="crop-measured-by-error">
                <Select value={form.measured_by} onValueChange={(value) => value && setForm((f) => ({ ...f, measured_by: value }))}>
                  <SelectTrigger id="crop-measured-by" data-testid="crop-measured-by" className="w-full">
                    {t(`cropAdmin.measure.${form.measured_by}`)}
                  </SelectTrigger>
                  <SelectContent>
                    {MEASURES.map((m) => (
                      <SelectItem key={m} value={m}>
                        {t(`cropAdmin.measure.${m}`)}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </Field>
            </div>
            {limit && (
              <Field id="crop-limit" label={t('cropAdmin.' + limit)} hint={t('cropAdmin.limitHint')} error={fields[limit] && errorText(fields[limit], t)}>
                <input id="crop-limit" data-testid="crop-limit" value={form[limit]} inputMode="decimal"
                  onChange={e => setForm({ ...form, [limit]: e.target.value })} className="w-full" style={CONTROL} />
              </Field>
            )}
            {save.error != null && general != null && (
              <ErrorState error={general} onRetry={() => save.variables && save.mutate(save.variables)} />
            )}
            <Button type="submit" data-testid="crop-submit" disabled={save.isPending} className="w-fit">
              {save.isPending ? t('cropAdmin.saving') : t('cropAdmin.save')}
            </Button>
          </form>
        </section>
      )}

      {saved && (
        <div data-testid="crop-saved">
          <Notice variant="success" title={t('cropAdmin.saved')} />
        </div>
      )}
      {toggle.error != null && <ErrorState error={toggle.error} />}

      {query.isLoading ? (
        <Loading testId="crops-loading" />
      ) : (
        <TableSurface>
          <DataTable
            columns={columns}
            data={query.data ?? []}
            mobileCards
            testId="crops-table"
            rowTestId="crop-row"
            empty={{ title: t('cropAdmin.noneTitle'), detail: t('cropAdmin.noneDetail') }}
          />
        </TableSurface>
      )}
    </section>
  )
}
