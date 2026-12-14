"use client"

import { useLocale, useTranslations } from "next-intl"

import { formatDate } from "@sayla/ui/lib/format"
import { formatMoney } from "@sayla/ui/lib/money"
import { useAttention, useOpenOrders } from "@/lib/use-scene-data"
import { DataState, Restricted } from "./data-state"
import { RecordTable } from "./record-table"
import { useOpenInOffice, useShip } from "./row-steps"
import { PriorityRows } from "./attention-panel"
import type { RegistryProps } from "./types"

function Panel({
  title,
  children,
}: {
  title: string
  children: React.ReactNode
}) {
  return (
    <section
      aria-label={title}
      className="@container flex flex-col gap-2 rounded-2xl border bg-card p-3 @min-[940px]:p-5"
    >
      <h3 className="px-1 text-sm font-semibold">{title}</h3>
      {children}
    </section>
  )
}

export function OrderList({ restricted }: RegistryProps) {
  const t = useTranslations("scenes")
  const locale = useLocale()
  const query = useOpenOrders(!restricted)
  const office = useOpenInOffice()
  const ship = useShip()
  if (restricted) return <Restricted title={t("pendingOrders")} />
  const rows = query.data?.data ?? []
  return (
    <Panel title={t("pendingOrders")}>
      <DataState query={query} empty={!rows.length} emptyTitle={t("noOrders")}>
        <RecordTable
          label={t("pendingOrders")}
          rows={rows}
          rowKey={(o) => o.id}
          name={(o) => o.number}
          nameLabel={t("table.order")}
          select="order"
          itemAttr="data-row"
          columns={[
            {
              key: "date",
              label: t("table.date"),
              value: (o) => formatDate(o.created_at, locale),
            },
            {
              key: "total",
              label: t("table.total"),
              numeric: true,
              strong: true,
              value: (o) =>
                formatMoney(o.total, o.decimals, o.currency, locale),
            },
          ]}
          actions={(o) => {
            const open = office(`/orders/${o.id}`)
            const step = ship(o)
            if (!step) return open ? { inline: open } : null
            return {
              inline: step,
              group: open
                ? { label: t("rowAction.more"), items: [open] }
                : undefined,
            }
          }}
        />
      </DataState>
    </Panel>
  )
}

export function StockList({ restricted }: RegistryProps) {
  const t = useTranslations("scenes")
  const query = useAttention()
  if (restricted || query.data?.data.stock === null)
    return <Restricted title={t("stockTitle")} />
  const rows = query.data?.data.stock?.below_minimum.items ?? []
  return (
    <Panel title={t("stockTitle")}>
      <DataState query={query} empty={!rows.length} emptyTitle={t("noStock")}>
        <ul>
          <PriorityRows
            source="stock"
            group={{
              kind: "stock.below_minimum",
              count: rows.length,
              actions: ["adjust"],
              impact: { open_orders: null },
              items: rows.map((row) => ({
                ...row,
                ref_id: row.product_id,
                label: row.product_name,
                acknowledged: false,
                open_orders: null,
                since: null,
                money: null,
              })),
            }}
          />
        </ul>
      </DataState>
    </Panel>
  )
}

export function InvoiceTable({ restricted }: RegistryProps) {
  const t = useTranslations("scenes")
  const locale = useLocale()
  const query = useAttention()
  if (restricted || query.data?.data.invoices === null)
    return <Restricted title={t("invoices")} />
  const rows = query.data?.data.invoices?.items ?? []
  return (
    <Panel title={t("invoices")}>
      <DataState
        query={query}
        empty={!rows.length}
        emptyTitle={t("noInvoices")}
      >
        <RecordTable
          label={t("invoices")}
          rows={rows}
          rowKey={(i) => i.id}
          name={(i) => i.number ?? i.customer_name ?? ""}
          nameLabel={t("table.invoice")}
          select="invoice"
          itemAttr="data-row"
          columns={[
            {
              key: "due",
              label: t("table.due"),
              value: (i) => (i.due_date ? formatDate(i.due_date, locale) : ""),
            },
            {
              key: "open",
              label: t("table.open"),
              numeric: true,
              strong: true,
              value: (i) => formatMoney(i.open, i.decimals, i.currency, locale),
            },
          ]}
        />
      </DataState>
    </Panel>
  )
}
