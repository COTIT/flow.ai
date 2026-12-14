import { useState, type FormEvent } from 'react'
import { useTranslation } from 'react-i18next'

import { ErrorState } from '@/components/ErrorState'
import { FormField } from '@/components/FormField'
import { CONTROL } from '@/components/controlStyles'
import { Button } from '@/components/ui/button'
import { Select, SelectContent, SelectItem, SelectTrigger } from '@/components/ui/select'
import { BUYER_CHANNELS, useUpdateBuyer, type Buyer } from '@/features/ops/useOpsReference'
import { fieldErrorsOf } from '@/lib/apiError'
import { errorText } from '@/lib/errors'

/**
 * Edit and retire a buyer (QA #21). A retired buyer keeps its demand and leaves the new-demand
 * picker. Name rules are the API's; its words are shown. Changes keep no history: the API has no
 * audit trail for buyers.
 */
export function BuyerActions({ buyer, onEdit }: { buyer: Buyer; onEdit: (buyer: Buyer) => void }) {
  const { t } = useTranslation()
  const update = useUpdateBuyer()
  return (
    <div className="flex flex-col gap-1">
      <div className="flex flex-wrap gap-2">
        <Button size="sm" variant="secondary" data-testid="buyer-edit" onClick={() => onEdit(buyer)}>
          {t('buyers.edit')}
        </Button>
        <Button
          size="sm"
          variant="ghost"
          data-testid="buyer-toggle-active"
          disabled={update.isPending}
          onClick={() => update.mutate({ id: buyer.id, is_active: !buyer.is_active })}
        >
          {buyer.is_active ? t('buyers.deactivate') : t('buyers.reactivate')}
        </Button>
      </div>
      {update.error ? (
        <p data-testid="buyer-toggle-error" role="alert" className="type-note font-medium" style={{ color: 'var(--flag-ink)' }}>
          {errorText(update.error, t)}
        </p>
      ) : null}
    </div>
  )
}

export function BuyerEditPanel({ buyer, onClose }: { buyer: Buyer; onClose: () => void }) {
  const { t } = useTranslation()
  const update = useUpdateBuyer()
  const [name, setName] = useState(buyer.name)
  const [channel, setChannel] = useState(buyer.channel)
  const [contact, setContact] = useState(buyer.contact_note ?? '')
  const refused = fieldErrorsOf(update.error, ['name', 'channel', 'contact_note'])
  const fieldError = (field: string) => (refused.fields[field] ? errorText(refused.fields[field], t) : undefined)

  const save = (event: FormEvent) => {
    event.preventDefault()
    if (update.isPending) return
    const note = contact.trim() || null
    update.mutate({
      id: buyer.id, name: name.trim(), channel,
      ...(note !== buyer.contact_note && { contact_note: note }),
    }, { onSuccess: onClose })
  }

  return (
    <section
      data-testid="buyer-edit-panel"
      className="flex w-full flex-col gap-3 p-4 sm:p-[18px]"
      style={{ border: '1px solid var(--rule)', borderRadius: 'var(--radius-card)', background: 'var(--paper)' }}
    >
      <h2 className="type-section" style={{ color: 'var(--ink-3)' }}>{t('buyers.editTitle', { name: buyer.name })}</h2>
      <form onSubmit={save} className="flex flex-col gap-3" noValidate>
        <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
          <FormField label={t('buyers.colName')} id="buyer-edit-name" error={fieldError('name')} errorTestId="buyer-edit-name-error">
            <input
              id="buyer-edit-name"
              data-testid="buyer-edit-name"
              value={name}
              onChange={(e) => setName(e.target.value)}
              className="w-full"
              style={CONTROL}
            />
          </FormField>
          <FormField label={t('buyers.colChannel')} id="buyer-edit-channel" error={fieldError('channel')} errorTestId="buyer-edit-channel-error">
            <Select value={channel} onValueChange={(value) => setChannel(value as Buyer['channel'])}>
              <SelectTrigger id="buyer-edit-channel" data-testid="buyer-edit-channel" className="w-full">
                {t(`buyers.channel.${channel}`)}
              </SelectTrigger>
              <SelectContent>
                {BUYER_CHANNELS.map((c) => (
                  <SelectItem key={c} value={c}>
                    {t(`buyers.channel.${c}`)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </FormField>
          <FormField label={t('buyers.colContact')} id="buyer-edit-contact-note" error={fieldError('contact_note')} errorTestId="buyer-edit-contact-note-error">
            <input
              id="buyer-edit-contact-note"
              data-testid="buyer-edit-contact-note"
              value={contact}
              maxLength={500}
              onChange={(e) => setContact(e.target.value)}
              className="w-full"
              style={CONTROL}
            />
          </FormField>
        </div>
        {update.error && refused.general != null ? (
          <div data-testid="buyer-edit-error">
            <ErrorState error={refused.general} />
          </div>
        ) : null}
        <div className="flex flex-wrap gap-2">
          <Button type="submit" data-testid="buyer-edit-save" disabled={update.isPending}>
            {update.isPending ? t('buyers.saving') : t('buyers.save')}
          </Button>
          <Button variant="ghost" data-testid="buyer-edit-cancel" onClick={onClose}>
            {t('buyers.cancel')}
          </Button>
        </div>
      </form>
    </section>
  )
}
