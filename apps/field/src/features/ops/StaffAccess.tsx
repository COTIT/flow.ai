import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { farmMembershipsCreate, farmMembershipsList, farmMembershipsRevoke } from '@sayla/api-client/endpoints/farm-memberships'
import { useSession } from '@/app/session'
import { workspaceId } from '@/app/workspace'
import { allPages } from '@/features/farmer/pages'
import { useOfficerCandidates } from './useVillageOfficers'
import { ConfirmDialog } from '@/components/ConfirmDialog'
import { ErrorState } from '@/components/ErrorState'
import { CONTROL, BUTTON_PRIMARY, BUTTON_SECONDARY } from '@/components/controlStyles'
import { Loading } from '@/components/controls'
import { formatTimestamp } from '@/lib/format'

type Decision = { role: string; user: string; name: string; revoke?: string }

export function StaffAccess() {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const session = useSession().data
  if (!session?.memberships.some(m => m.role === 'admin' && !m.revoked_at && m.project_id === workspaceId())) return null
  return <details className="rounded-lg border border-rule bg-paper p-4" onToggle={e => setOpen(e.currentTarget.open)}>
    <summary className="min-h-12 cursor-pointer py-3 font-semibold">{t('extra.staff')}</summary>
    {open && <StaffList me={session.userId} />}
  </details>
}

function StaffList({ me }: {me: string}) {
  const { t } = useTranslation()
  const ws = workspaceId()
  const client = useQueryClient()
  const [decision, setDecision] = useState<Decision | null>(null)
  const [user, setUser] = useState('')
  const [role, setRole] = useState('ops')
  const candidates = useOfficerCandidates(true)
  const key = ['staffAccess', ws]
  const roles = useQuery({
    queryKey: key,
    queryFn: () => allPages(p => farmMembershipsList(ws, p)),
  })
  const update = useMutation({
    mutationFn: async (d: Decision) => {
      if (d.revoke) await farmMembershipsRevoke(ws, d.revoke)
      else await farmMembershipsCreate(ws, { user_id: d.user, role: d.role })
    },
    onSuccess: async () => {
      setUser('')
      await client.invalidateQueries({ queryKey: key })
    },
    onSettled: () => setDecision(null),
  })
  if (roles.error || candidates.error) return <ErrorState error={roles.error ?? candidates.error}
    onRetry={() => { void roles.refetch(); void candidates.refetch() }} />
  if (!roles.data || !candidates.data) return <Loading />
  const current = roles.data.filter(m => !m.revoked_at && (m.role === 'ops' || m.role === 'admin'))
  const available = candidates.data.filter(c => c.id !== me && !current.some(m => m.user.id === c.id && m.role === role))
  const selected = available.find(m => m.id === user)
  return <section className="grid gap-3">
    <p>{t('extra.staffHint')}</p>
    {current.map(m => <div key={m.id} className="flex flex-wrap items-center justify-between gap-2">
      <span className="wrap-anywhere">{m.user.name} · {t('role.' + m.role)} · {formatTimestamp(m.created_at)}</span>
      {m.user.id !== me && <button style={BUTTON_SECONDARY} disabled={update.isPending}
        onClick={() => setDecision({ user: m.user.id, name: m.user.name, role: m.role, revoke: m.id })}>{t('extra.revoke')}</button>}
    </div>)}
    <label>{t('extra.role')} <select style={CONTROL} value={role} onChange={e => { setRole(e.target.value); setUser('') }}>
      <option value="ops">{t('role.ops')}</option><option value="admin">{t('role.admin')}</option>
    </select></label>
    <label>{t('extra.member')} <select className="max-w-full" style={CONTROL} value={user} onChange={e => setUser(e.target.value)}>
      <option value="">{t('extra.pick')}</option>
      {available.map(m => <option key={m.id} value={m.id}>{m.name} · {m.email || m.id.slice(-8)}</option>)}
    </select></label>
    <button style={BUTTON_PRIMARY} disabled={!selected || update.isPending}
      onClick={() => selected && setDecision({ role, user, name: selected.name })}>{t('extra.grant')}</button>
    {update.error && <ErrorState error={update.error} />}
    {decision && <ConfirmDialog title={t(decision.revoke ? 'extra.revoke' : 'extra.grant')}
      detail={decision.name + ' · ' + t('role.' + decision.role) + ' · ' + t('selectRole.wholeProject')}
      confirmLabel={t(decision.revoke ? 'extra.revoke' : 'extra.grant')} cancelLabel={t('common.close')}
      confirming={update.isPending} onCancel={() => setDecision(null)} onConfirm={() => update.mutate(decision)} />}
  </section>
}
