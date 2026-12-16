import { useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Notice } from '@sayla/ui/components/notice'
import type { DispatchOptions, DispatchWarehouse } from '@sayla/api-client/model'
import { ConfirmDialog } from '@/components/ConfirmDialog'
import { ErrorState } from '@/components/ErrorState'
import { FormField } from '@/components/FormField'
import { CONTROL } from '@/components/controlStyles'
import { Card } from '@/components/controls'
import { Button } from '@/components/ui/button'
import { fieldErrorsOf } from '@/lib/apiError'
import { errorText } from '@/lib/errors'
import { useSaveWarehouse } from './useSupply'

export function WarehouseSetup({ options }: { options: DispatchOptions }) {
  const { t } = useTranslation()
  const save = useSaveWarehouse()
  const [open, setOpen] = useState(false)
  const [editing, setEditing] = useState<DispatchWarehouse | 'new' | null>(null)
  const [confirm, setConfirm] = useState<DispatchWarehouse | null>(null)
  const [name, setName] = useState('')
  const submitting = useRef(false)
  const rows = options.receiving_warehouses
  const first = !rows.length
  const canAdd = options.can_create_warehouse
  const canRename = options.can_update_warehouse
  const canSetDefault = options.can_set_default_warehouse
  const refused = fieldErrorsOf(save.error, ['name', 'slug'])
  const error = refused.fields.slug ? t('supply.warehouseTaken')
    : refused.fields.name ? errorText(refused.fields.name, t) : undefined

  if (first && !canAdd) return (
    <div data-testid="dispatch-no-warehouses"><Notice variant="info" title={t('supply.noWarehouses')} /></div>
  )
  if (!canAdd && !canRename && !canSetDefault) return null

  const start = (row: DispatchWarehouse | 'new') => {
    save.reset()
    setName(row === 'new' ? '' : row.name)
    setEditing(row)
  }
  const rename = editing && editing !== 'new' ? editing : null
  const optionsForSave = {
    onSuccess: () => { setEditing(null); setName('') },
    onSettled: () => { submitting.current = false; setConfirm(null) },
  }

  return (
    <Card className="flex flex-col gap-3 p-4 sm:p-[18px]">
      {!first && (
        <Button type="button" variant="secondary" className="w-fit" aria-expanded={open}
          disabled={save.isPending} onClick={() => setOpen(!open)}>{t('supply.manageWarehouses')}</Button>
      )}
      {!first && open && (
        <>
          <ul className="divide-y divide-[var(--rule)]">
            {rows.map(row => (
              <li key={row.id} className="flex flex-wrap items-center gap-2 py-2">
                <span className="mr-auto wrap-anywhere">{row.name}
                  {row.id === options.default_warehouse_id && <> · {t('supply.defaultWarehouse')}</>}
                </span>
                {canRename && <Button type="button" variant="secondary" disabled={!!editing || save.isPending}
                  aria-label={t('supply.rename') + ' ' + row.name} onClick={() => start(row)}>{t('supply.rename')}</Button>}
                {canSetDefault && row.id !== options.default_warehouse_id && (
                  <Button type="button" variant="secondary" disabled={!!editing || save.isPending}
                    aria-label={t('supply.makeDefault') + ' ' + row.name}
                    onClick={() => { save.reset(); setConfirm(row) }}>{t('supply.makeDefault')}</Button>
                )}
              </li>
            ))}
          </ul>
          {canAdd && !editing && <Button type="button" className="w-fit" disabled={save.isPending}
            onClick={() => start('new')}>{t('supply.createWarehouse')}</Button>}
        </>
      )}
      {(first || (open && editing)) && (rename ? canRename : canAdd) && (
        <form data-testid="warehouse-setup" className="flex flex-col gap-3" onSubmit={event => {
          event.preventDefault()
          if (submitting.current || !name.trim()) return
          submitting.current = true
          save.mutate(rename ? { action: 'rename', id: rename.id, name: name.trim() }
            : { action: 'create', name: name.trim() }, optionsForSave)
        }}>
          <h2 className="font-semibold">{first ? t('supply.setupWarehouse') : rename ? t('supply.rename') : t('supply.createWarehouse')}</h2>
          <FormField label={t('supply.warehouseName')} id="warehouse-name" hint={first ? t('supply.warehouseHint') : undefined}
            error={error} errorTestId="warehouse-name-error">
            <input id="warehouse-name" data-testid="warehouse-name" className="w-full" style={CONTROL} value={name}
              maxLength={150} disabled={save.isPending} onChange={event => {
                setName(event.target.value)
                if (save.error) save.reset()
              }} />
          </FormField>
          <div className="flex flex-wrap gap-2">
            <Button type="submit" data-testid={rename ? 'warehouse-rename' : 'warehouse-create'}
              disabled={!name.trim() || name.trim() === rename?.name || save.isPending}>
              {t(rename ? 'officerEdit.save' : 'supply.createWarehouse')}
            </Button>
            {!first && <Button type="button" variant="secondary" disabled={save.isPending}
              onClick={() => { setEditing(null); save.reset() }}>{t('officerEdit.cancel')}</Button>}
          </div>
        </form>
      )}
      {refused.general != null && <ErrorState error={refused.general} />}
      {confirm && canSetDefault && <ConfirmDialog title={t('supply.makeDefault') + ' · ' + confirm.name}
        detail={t('supply.warehouseHint')} confirmLabel={t('supply.makeDefault')} cancelLabel={t('officerEdit.cancel')}
        confirming={save.isPending} onCancel={() => setConfirm(null)} onConfirm={() => {
          if (submitting.current) return
          submitting.current = true
          save.mutate({ action: 'default', id: confirm.id }, optionsForSave)
        }} />}
    </Card>
  )
}
