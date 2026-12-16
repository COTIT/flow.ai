import { useCallback, useMemo, useRef, useState } from 'react'
import { getRouteApi } from '@tanstack/react-router'
import { createColumnHelper } from '@tanstack/react-table'
import { ChevronDown, ChevronUp } from 'lucide-react'
import { useTranslation } from 'react-i18next'

import { DataTable } from '@/components/DataTable'
import { ErrorState } from '@/components/ErrorState'
import { OfferedPills } from '@/components/OfferedPills'
import { PageHeader } from '@/components/PageHeader'
import { ResourceTabs } from '@/components/ResourceTabs'
import { TableSurface } from '@/components/TableSurface'
import { IndicativePill, Loading } from '@/components/controls'
import { Button } from '@/components/ui/button'
// Shared reference data, not a farmer-only concern: the same catalogue rows
// drive the farmer's Resources screen (§6.3) and this ops list (§7.4), scoped
// the same way by app_projects(). One hook per kind, two readers.
import { useEquipmentList, type EquipmentItem } from '@/features/farmer/useEquipment'
import { useLoanProducts, type LoanItem } from '@/features/farmer/useResources'
import { kindOf, type ResourceKind } from '@/features/farmer/resourceKind'
import { CatalogueCategories } from '@/features/ops/CatalogueCategories'
import { CatalogueManagePanel, type Listing } from './CatalogueManagePanel'
import { CatalogueCreatePanel } from '@/features/ops/CatalogueCreatePanel'
import { formatKw, formatPrice } from '@/lib/format'

/** A figure that is genuinely absent reads as absent, never as zero. */
const DASH = '—'

const route = getRouteApi('/_ops/ops/catalogue')

/**
 * Spec 7.4 — `/ops/catalogue`, the RESOURCE catalogue (5 Oct 2026): equipment
 * offered to rent and/or buy, and loan listings. Ops adds rows; the database
 * decides what a row may hold.
 *
 * `rated_power_kw` and every price are nullable. A null rated power causes
 * `pue_recompute_estimate` to DELETE the estimate rather than zero it
 * (business-rules §3), so null renders as absent, never as "0.000 kW".
 *
 * Loans are LISTINGS: a name, a description and an indicative range. No
 * finance terms — research item C is open — and never an offer.
 */
export function CatalogueScreen() {
  const { t } = useTranslation()
  const search = route.useSearch()
  const navigate = route.useNavigate()
  const kind = kindOf(search)
  const [createOpen, setCreateOpen] = useState(false)
  const [selected, setSelected] = useState<Listing | null>(null)
  const trigger = useRef<HTMLButtonElement | null>(null)
  const manage = useCallback((listing: Listing, button: HTMLButtonElement) => {
    trigger.current = button
    setCreateOpen(false)
    setSelected(listing)
  }, [])
  const close = () => {
    setSelected(null)
    trigger.current?.focus()
  }

  const setKind = (next: ResourceKind) => {
    setCreateOpen(false)
    setSelected(null)
    void navigate({ search: next === 'loan' ? { kind: 'loan' } : {} })
  }

  return (
    <section className="flex flex-col gap-4">
      <PageHeader
        title={t('catalogue.title')}
        description={<span data-testid="catalogue-note">{t('catalogue.note')}</span>}
        actions={
          <Button
            type="button"
            data-testid="catalogue-create-open"
            aria-expanded={createOpen}
            aria-controls="catalogue-create-panel"
            variant={createOpen ? 'secondary' : 'primary'}
            onClick={() => { setSelected(null); setCreateOpen((open) => !open) }}
          >
            {createOpen ? t('common.close') : t(`catalogue.add.${kind}`)}
            {createOpen ? <ChevronUp aria-hidden size={16} /> : <ChevronDown aria-hidden size={16} />}
          </Button>
        }
      />

      {/* A literal anchor for the guided tour, which cannot point at a templated id. */}
      <div data-testid="catalogue-kinds" className="w-fit">
        <ResourceTabs value={kind} onChange={setKind} testIdPrefix="catalogue" />
      </div>

      {createOpen && <CatalogueCreatePanel kind={kind} onClose={() => setCreateOpen(false)} />}

      {selected && <CatalogueManagePanel key={selected.id} listing={selected} onClose={close} />}
      {kind === 'equipment' ? <EquipmentTable manage={manage} /> : <LoanTable manage={manage} />}

      {kind === 'equipment' && <CatalogueCategories />}
    </section>
  )
}

type Manage = (listing: Listing, button: HTMLButtonElement) => void

function ManageButton({ listing, manage }: { listing: Listing; manage: Manage }) {
  const { t } = useTranslation()
  return (
    <div className="flex flex-wrap items-center gap-2">
      <span>{t(listing.is_active ? 'catalogue.active' : 'catalogue.retired')}</span>
      <Button type="button" variant="secondary" data-testid="catalogue-manage"
        aria-label={t('catalogue.manage') + ' ' + listing.name + ' · ' + listing.code}
        onClick={e => manage(listing, e.currentTarget)}>{t('catalogue.manage')}</Button>
    </div>
  )
}

function EquipmentTable({ manage }: { manage: Manage }) {
  const { t, i18n } = useTranslation()
  const query = useEquipmentList(true)

  const columns = useMemo(() => {
    const col = createColumnHelper<EquipmentItem>()
    const money = (value: EquipmentItem['indicative_price'], testId: string) => (
      /* The tag travels with the number, and absent stays absent. */
      <span data-testid={testId} className="inline-flex flex-wrap items-baseline justify-end gap-2">
        {value === null ? (
          <span className="tabular">{DASH}</span>
        ) : (
          <>
            <span className="tabular font-semibold">{formatPrice(value, i18n.language)}</span>
            <IndicativePill />
          </>
        )}
      </span>
    )
    return [
      col.accessor('name', { header: t('catalogue.colName') }),
      col.accessor('category_name', { header: t('catalogue.colCategory') }),
      col.display({
        id: 'offered',
        header: t('catalogue.colOffered'),
        cell: (c) => <OfferedPills canRent={c.row.original.can_rent} canBuy={c.row.original.can_buy} testId="catalogue-offered" />,
      }),
      col.accessor('rated_power_kw', {
        meta: { numeric: true },
        header: t('catalogue.colPower'),
        cell: (c) => <span className="tabular">{c.getValue() === null ? DASH : formatKw(c.getValue() as number)}</span>,
      }),
      col.accessor('typical_hours_per_day', {
        meta: { numeric: true },
        header: t('catalogue.colHours'),
        cell: (c) => <span className="tabular">{c.getValue() ?? DASH}</span>,
      }),
      col.accessor('typical_days_per_week', {
        meta: { numeric: true },
        header: t('catalogue.colDays'),
        cell: (c) => <span className="tabular">{c.getValue() ?? DASH}</span>,
      }),
      // Sorted by minor units; shown as Money.
      col.accessor((r) => r.indicative_price?.minor ?? null, {
        id: 'indicative_price',
        header: t('catalogue.colPrice'),
        meta: { numeric: true },
        cell: (c) => money(c.row.original.indicative_price, 'catalogue-price'),
      }),
      // Sorted by minor units; shown as Money.
      col.accessor((r) => r.indicative_rent_per_day?.minor ?? null, {
        id: 'indicative_rent_per_day',
        header: t('catalogue.colRent'),
        meta: { numeric: true },
        cell: (c) => money(c.row.original.indicative_rent_per_day, 'catalogue-rent'),
      }),
      col.display({
        id: 'manage',
        header: t('catalogue.status'),
        cell: c => <ManageButton listing={c.row.original} manage={manage} />,
      }),
    ]
  }, [t, i18n.language, manage])

  if (query.error) return <ErrorState error={query.error} onRetry={() => void query.refetch()} />
  if (query.isLoading) return <Loading testId="catalogue-loading" />

  return (
    <TableSurface>
      <DataTable mobileCards
        columns={columns}
        data={query.items}
        testId="catalogue-table"
        rowTestId="catalogue-row"
        empty={{ title: t('equipment.noneTitle'), detail: t('equipment.noneDetail') }}
      />
    </TableSurface>
  )
}

function LoanTable({ manage }: { manage: Manage }) {
  const { t, i18n } = useTranslation()
  const query = useLoanProducts(true)

  const columns = useMemo(() => {
    const col = createColumnHelper<LoanItem>()
    return [
      col.accessor('name', { header: t('catalogue.colLoan') }),
      col.accessor('description', {
        header: t('catalogue.colDescription'),
        cell: (c) => c.getValue() ?? DASH,
      }),
      col.display({
        id: 'range',
        header: t('catalogue.colRange'),
        meta: { numeric: true },
        cell: (c) => (
          <span data-testid="catalogue-loan-range" className="inline-flex flex-wrap items-baseline justify-end gap-2">
            <span className="tabular font-semibold">
              {formatPrice(c.row.original.indicative_min, i18n.language)} –{' '}
              {formatPrice(c.row.original.indicative_max, i18n.language)}
            </span>
            <IndicativePill />
          </span>
        ),
      }),
      col.display({
        id: 'manage',
        header: t('catalogue.status'),
        cell: c => <ManageButton listing={c.row.original} manage={manage} />,
      }),
    ]
  }, [t, i18n.language, manage])

  if (query.error) return <ErrorState error={query.error} onRetry={() => void query.refetch()} />
  if (query.isLoading) return <Loading testId="catalogue-loading" />

  return (
    <div className="flex flex-col gap-3">
      <p data-testid="catalogue-loan-note" className="type-note" style={{ color: 'var(--ink-2)', textWrap: 'pretty' }}>
        {t('resources.loanNote')}
      </p>
      <TableSurface>
        <DataTable mobileCards
          columns={columns}
          data={query.items}
          testId="catalogue-loans-table"
          rowTestId="catalogue-loan-row"
          empty={{ title: t('resources.noLoansTitle'), detail: t('resources.noLoansDetail') }}
        />
      </TableSurface>
    </div>
  )
}
