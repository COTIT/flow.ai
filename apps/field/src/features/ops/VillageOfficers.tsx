import { useState } from 'react'
import { Notice } from '@verzo/ui/components/notice'
import { useTranslation } from 'react-i18next'

import { ErrorState } from '@/components/ErrorState'
import { Loading } from '@/components/controls'
import { Button } from '@/components/ui/button'
import { Select, SelectContent, SelectItem, SelectTrigger } from '@/components/ui/select'
import {
  useAssignOfficer,
  useOfficerCandidates,
  useRevokeOfficer,
  useVillageOfficers,
} from '@/features/ops/useVillageOfficers'

/**
 * #3 — which field officers work in each village. ops/admin assign a workspace member as officer
 * for one village, or take the role back. Who may grant whom is the API's rule; its refusal shows.
 */
export function VillageOfficers({ villages }: { villages: Array<{ id: string; name: string }> }) {
  // No village yet (or still loading): nothing to assign to, so nothing is read.
  return villages.length === 0 ? null : <OfficerList villages={villages} />
}

function OfficerList({ villages }: { villages: Array<{ id: string; name: string }> }) {
  const { t } = useTranslation()
  const officers = useVillageOfficers()
  const revoke = useRevokeOfficer()
  // The village whose assign form is open, or null.
  const [assigning, setAssigning] = useState<string | null>(null)

  return (
    <section data-testid="village-officers" className="flex flex-col gap-3">
      <div>
        <h2 className="type-section" style={{ color: 'var(--ink-2)' }}>{t('villageOfficers.title')}</h2>
        <p className="type-note" style={{ color: 'var(--ink-3)' }}>{t('villageOfficers.lead')}</p>
      </div>
      {officers.error ? (
        <ErrorState error={officers.error} onRetry={() => void officers.refetch()} />
      ) : officers.isLoading ? (
        <Loading testId="village-officers-loading" />
      ) : (
        <ul className="flex flex-col gap-2">
          {villages.map((village) => {
            const here = (officers.data ?? []).filter((m) => m.village_id === village.id)
            return (
              <li
                key={village.id}
                data-testid="village-officer-row"
                data-village={village.id}
                className="flex flex-col gap-2 p-3"
                style={{ border: '1px solid var(--rule)', borderRadius: 'var(--radius-card)', background: 'var(--paper)' }}
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="font-semibold">{village.name}</span>
                  <Button
                    type="button"
                    size="sm"
                    variant="secondary"
                    data-testid="officer-assign-open"
                    aria-expanded={assigning === village.id}
                    onClick={() => setAssigning((open) => (open === village.id ? null : village.id))}
                  >
                    {assigning === village.id ? t('common.close') : t('villageOfficers.assign')}
                  </Button>
                </div>
                {here.length === 0 ? (
                  <p data-testid="officer-none" className="type-note" style={{ color: 'var(--ink-3)' }}>
                    {t('villageOfficers.none')}
                  </p>
                ) : (
                  <ul className="flex flex-wrap gap-2">
                    {here.map((m) => (
                      <li
                        key={m.id}
                        data-testid="officer-chip"
                        className="inline-flex items-center gap-2 px-3 py-1"
                        style={{ border: '1px solid var(--rule-2)', borderRadius: 'var(--radius-pill)' }}
                      >
                        <span>{m.user.name}</span>
                        <Button
                          type="button"
                          size="sm"
                          variant="ghost"
                          data-testid="officer-revoke"
                          aria-label={t('villageOfficers.removeLabel', { name: m.user.name, village: village.name })}
                          disabled={revoke.isPending}
                          onClick={() => revoke.mutate(m.id)}
                        >
                          {t('villageOfficers.remove')}
                        </Button>
                      </li>
                    ))}
                  </ul>
                )}
                {assigning === village.id && (
                  <AssignForm
                    villageId={village.id}
                    taken={here.map((m) => m.user.id)}
                    onDone={() => setAssigning(null)}
                  />
                )}
              </li>
            )
          })}
        </ul>
      )}
      {revoke.error != null && <ErrorState error={revoke.error} />}
    </section>
  )
}

function AssignForm({ villageId, taken, onDone }: { villageId: string; taken: string[]; onDone: () => void }) {
  const { t } = useTranslation()
  const candidates = useOfficerCandidates(true)
  const assign = useAssignOfficer()
  const [userId, setUserId] = useState('')
  const options = (candidates.data ?? []).filter((c) => !taken.includes(c.id))
  const chosen = options.find((c) => c.id === userId)

  if (candidates.error) return <ErrorState error={candidates.error} onRetry={() => void candidates.refetch()} />
  if (candidates.isLoading) return <Loading testId="officer-candidates-loading" />
  if (options.length === 0) {
    return (
      <div data-testid="officer-no-candidates">
        <Notice variant="info" title={t('villageOfficers.noCandidatesTitle')}>{t('villageOfficers.noCandidatesDetail')}</Notice>
      </div>
    )
  }

  return (
    <form
      className="flex flex-wrap items-end gap-2"
      onSubmit={(e) => {
        e.preventDefault()
        if (userId) assign.mutate({ userId, villageId }, { onSuccess: onDone })
      }}
    >
      <label className="flex min-w-0 flex-1 flex-col gap-1.5" style={{ fontSize: 13, fontWeight: 600, color: 'var(--ink-2)' }}>
        {t('villageOfficers.person')}
        <Select value={userId} onValueChange={(value) => setUserId(value ?? '')}>
          <SelectTrigger data-testid="officer-candidate" className="w-full">
            {chosen ? label(chosen) : t('villageOfficers.choose')}
          </SelectTrigger>
          <SelectContent>
            {options.map((c) => (
              <SelectItem key={c.id} value={c.id}>
                {label(c)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </label>
      <Button type="submit" data-testid="officer-assign-submit" disabled={!userId || assign.isPending}>
        {t('villageOfficers.assignSubmit')}
      </Button>
      {assign.error != null && (
        <div className="w-full">
          <ErrorState error={assign.error} />
        </div>
      )}
    </form>
  )
}

/** Name, and email when there is one: two members may share a name. */
const label = (c: { name: string; email?: string | null }) => (c.email ? `${c.name} · ${c.email}` : c.name)
