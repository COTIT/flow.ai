import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { farmSupplyList, farmSupplyCorrectionList } from '@sayla/api-client/endpoints/farm-supply'
import type { BatchResource } from '@sayla/api-client/model'
import { workspaceId } from '@/app/workspace'
import { useSupplyTransfers } from './useSupply'
import { allPages } from '@/features/farmer/pages'
import { useVillageCapacity } from '../useOpsReference'
import { useAllCrops } from '../useCropAdmin'
import { ErrorState } from '@/components/ErrorState'
import { Loading } from '@/components/controls'
import { CONTROL } from '@/components/controlStyles'
import { formatTimestamp } from '@/lib/format'
import { localisedName } from '@/lib/names'
import { WorkbookDownload } from '../WorkbookDownload'
import { transfersFor } from './lotExport'

export function LotTrace() {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  return <details className="min-w-0 rounded-lg border border-rule bg-paper p-4" onToggle={e => setOpen(e.currentTarget.open)}>
    <summary className="min-h-12 cursor-pointer py-3 font-semibold">{t('extra.trace')}</summary>
    {open && <TraceList />}
  </details>
}

function TraceList() {
  const { t, i18n } = useTranslation()
  const ws = workspaceId()
  const [search, setSearch] = useState('')
  const [village, setVillage] = useState('')
  const [id, setId] = useState('')
  const batches = useQuery({
    queryKey: ['lot-trace', ws], gcTime: 0,
    queryFn: () => allPages(p => farmSupplyList(ws, p)),
  })
  const villages = useVillageCapacity()
  const crops = useAllCrops()
  const failed = [batches, villages, crops].find(q => q.error)
  if (failed?.error) return <ErrorState error={failed.error} onRetry={() => void failed.refetch()} />
  if (!batches.data || !villages.data || !crops.data) return <Loading />
  const names = new Map(villages.data.map(v => [v.id, v.name]))
  const labels = new Map(crops.data.map(c => [c.id, localisedName(c, i18n.resolvedLanguage)]))
  const matching = batches.data.filter(b => (!village || b.village_id === village) &&
    [b.lot.code, b.lot.public_code].some(s => s.toLowerCase().includes(search.trim().toLowerCase())))
  const selected = matching.find(b => b.id === id)
  const exportRows = () => [
    [t('extra.lot'),t('extra.village'),t('demand.colCrop'),t('extra.originalKg'),t('extra.recorded')],
    ...matching.map(b => [b.lot.code,names.get(b.village_id) ?? '—',labels.get(b.crop_id) ?? '—',Number(b.kg_total),b.created_at]),
  ]
  return <div className="grid min-w-0 gap-3">
    <label>{t('extra.village')} <select className="max-w-full" style={CONTROL} value={village}
      onChange={e => { setVillage(e.target.value); setId('') }}>
      <option value="">{t('extra.allVillages')}</option>
      {villages.data.map(v => <option key={v.id} value={v.id}>{v.name} · {v.code}</option>)}
    </select></label>
    <label>{t('extra.lot')} <input className="max-w-full" style={CONTROL} type="search" value={search}
      onChange={e => { setSearch(e.target.value); setId('') }} /></label>
    {matching.length > 0 && <WorkbookDownload name="ruaha-lots" rows={exportRows}
      label={t('extra.export', { count: matching.length })} />}
    <p>{t('extra.lotHint')}</p>
    <label>{t('extra.inspect')} <select className="max-w-full" value={id} style={CONTROL} onChange={e => setId(e.target.value)}>
      <option value="">{t('extra.pick')}</option>
      {matching.map(b => <option key={b.id} value={b.id}>{b.lot.code} · {names.get(b.village_id)} · {formatTimestamp(b.created_at)}</option>)}
    </select></label>
    {selected && <Trace key={selected.id} batch={selected} />}
  </div>
}

function Trace({batch}: {batch: BatchResource}) {
  const { t } = useTranslation()
  const ws = workspaceId()
  const transfers = useSupplyTransfers()
  const corrections = useQuery({
    queryKey: ['lot-corrections', ws, batch.id], gcTime: 0,
    queryFn: () => allPages(p => farmSupplyCorrectionList(ws, { ...p, batch_id: batch.id })),
  })
  const failed = transfers.error ? transfers : corrections.error ? corrections : null
  if (failed?.error) return <ErrorState error={failed.error} onRetry={() => void failed.refetch()} />
  if (!transfers.data || !corrections.data) return <Loading />
  const outbound = transfersFor(batch, transfers.data)
  return <article className="grid gap-2 wrap-anywhere">
    <h3>{batch.lot.code} · {formatTimestamp(batch.created_at)} · {batch.kg_total} kg</h3>
    {batch.lines.map(line => <p key={line.share_id}>{line.farmer_name} · {line.kg} kg</p>)}
    <h4>{t('extra.corrections')}</h4>
    {corrections.data.map(c => <p key={c.id}>{formatTimestamp(c.requested_at)} · {c.status} · {c.net_kg} kg</p>)}
    {!corrections.data.length && <p>—</p>}
    <h4>{t('extra.transfers')}</h4>
    {outbound.map(row => <p key={row.id}>{row.partner.display_name} · {formatTimestamp(row.dispatched_at)} · {row.quantity} kg
      {row.received_at && <> → {row.to_lot?.code} · {formatTimestamp(row.received_at)} · {row.received_quantity} kg</>}</p>)}
    {!outbound.length && <p>—</p>}
  </article>
}
