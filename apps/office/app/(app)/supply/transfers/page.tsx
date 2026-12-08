"use client"

import * as React from "react"
import Link from "next/link"
import { useRouter } from "next/navigation"
import { useTranslations } from "next-intl"
import { useQueryClient } from "@tanstack/react-query"

import { useSession } from "@verzo/api-client/auth"
import { useProductsList } from "@verzo/api-client/endpoints/products"
import {
  getSupplyChainListQueryKey,
  useSupplyChainList,
  useSupplyChainReceive,
} from "@verzo/api-client/endpoints/supply-chain"
import { useWarehousesList } from "@verzo/api-client/endpoints/warehouses"
import type { SupplyTransferResource } from "@verzo/api-client/model"
import { ApiError, fieldErrors } from "@verzo/ui/components/api-error"
import { Badge } from "@verzo/ui/components/badge"
import { Button } from "@verzo/ui/components/button"
import { Notice } from "@verzo/ui/components/notice"
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@verzo/ui/components/dialog"
import { Input } from "@verzo/ui/components/input"
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@verzo/ui/components/table"
import { useRights } from "@/lib/can"
import { Field, selectClass } from "@/components/field"
import { CardState, ListCard, ListPager, ListSkeleton } from "@/components/list"
import { StatusBadge } from "@/components/status-badge"
import { Capped, Empty, LoadError } from "@/components/states"

export default function SupplyTransfersPage() {
  const t = useTranslations()
  // Receiving makes a batch (product.update) from the product and warehouse lists it reads.
  const { may } = useRights()
  const mayReceive =
    may("product.update") && may("product.list") && may("warehouse.list")
  const workspaceId = useSession((s) => s.workspaceId) ?? ""
  const [page, setPage] = React.useState(1)
  const transfers = useSupplyChainList(
    workspaceId,
    { page },
    { query: { enabled: Boolean(workspaceId) } }
  )
  const label = (group: string, key: string) =>
    t.has(`supply.${group}.${key}`) ? t(`supply.${group}.${key}`) : key

  const columns = [
    { label: t("supply.partner") },
    { label: t("supply.direction") },
    { label: t("supply.fromLot") },
    { label: t("supply.quantity"), right: true },
    { label: t("lots.status") },
    { label: t("supply.received") },
  ]

  return (
    <ListCard
      query={transfers}
      count={
        transfers.data
          ? t("supply.transfersCount", { total: transfers.data.meta.total })
          : null
      }
      pager={
        transfers.data?.data.length ? (
          <ListPager meta={transfers.data.meta} onPage={setPage} />
        ) : null
      }
    >
      {transfers.isPending ? (
        <ListSkeleton columns={columns} />
      ) : transfers.isError ? (
        <CardState>
          <LoadError
            error={transfers.error}
            onRetry={() => void transfers.refetch()}
          />
        </CardState>
      ) : transfers.data.data.length === 0 ? (
        <CardState>
          <Empty title={t("supply.noTransfers")} />
        </CardState>
      ) : (
        <Table>
          <TableHeader>
            <TableRow>
              {columns.map((c) => (
                <TableHead
                  key={c.label}
                  className={c.right ? "text-right" : undefined}
                >
                  {c.label}
                </TableHead>
              ))}
              <TableHead>
                <span className="sr-only">{t("appKeys.actions")}</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {transfers.data.data.map((tr) => (
              <TableRow key={tr.id}>
                <TableCell className="font-semibold">
                  {tr.partner.name}
                </TableCell>
                <TableCell data-m="hide" className="text-muted-foreground">
                  {label("transferDirections", tr.direction)}
                </TableCell>
                <TableCell data-m="sub">
                  {tr.from_lot.code}{" "}
                  <span className="font-mono text-xs tracking-[0.04em] text-muted-foreground">
                    {tr.from_lot.public_code}
                  </span>
                  {tr.direction === "incoming" &&
                  (tr.from_lot.status === "recalled" ||
                    tr.from_lot.status === "quarantine") ? (
                    <Badge variant="red" className="ml-2">
                      {tr.from_lot.status === "recalled"
                        ? t("supplyWarn.badgeRecalled")
                        : t("supplyWarn.badgeQuarantine")}
                    </Badge>
                  ) : null}
                </TableCell>
                <TableCell data-m="right" className="text-right tabular-nums">
                  {tr.quantity}
                </TableCell>
                <TableCell data-m="badge">
                  <StatusBadge
                    status={tr.status === "received" ? "active" : tr.status}
                    label={label("transferStatuses", tr.status)}
                  />
                </TableCell>
                <TableCell data-m="sub">
                  {tr.to_lot ? (
                    <Link
                      className="underline-offset-4 hover:underline"
                      href={`/lots/${tr.to_lot.id}`}
                    >
                      {t("supply.receivedInto", {
                        quantity: tr.received_quantity ?? "",
                        code: tr.to_lot.code,
                      })}
                    </Link>
                  ) : (
                    "—"
                  )}
                </TableCell>
                <TableCell data-m="sub" className="text-right">
                  {tr.direction === "incoming" &&
                  tr.status === "dispatched" &&
                  mayReceive ? (
                    <ReceiveDialog transfer={tr} />
                  ) : null}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
    </ListCard>
  )
}

/** Take a dispatched transfer into a new lot here; once only, so the dialog says so. */
function ReceiveDialog({ transfer }: { transfer: SupplyTransferResource }) {
  const t = useTranslations()
  const router = useRouter()
  const queryClient = useQueryClient()
  const workspaceId = useSession((s) => s.workspaceId) ?? ""
  const [open, setOpen] = React.useState(false)
  const enabled = { query: { enabled: open && Boolean(workspaceId) } }
  // shortcut: first 100 products and warehouses in the pickers; add search when catalogs grow.
  const products = useProductsList(workspaceId, { page_size: 100 }, enabled)
  const warehouses = useWarehousesList(workspaceId, { page_size: 100 }, enabled)
  const eligibleProducts =
    products.data?.data.filter((p) => p.should_mutate_stock) ?? []
  const receive = useSupplyChainReceive({
    mutation: {
      onSuccess: ({ data }) => {
        void queryClient.invalidateQueries({
          queryKey: getSupplyChainListQueryKey(workspaceId),
        })
        setOpen(false)
        if (data.to_lot) router.push(`/lots/${data.to_lot.id}?done=received`)
      },
    },
  })
  const errors = fieldErrors(receive.error)

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => {
        setOpen(o)
        if (!o) receive.reset()
      }}
    >
      <DialogTrigger
        render={<Button />}
        aria-label={t("supply.receiveFrom", { code: transfer.from_lot.code })}
      >
        {t("supply.receive")}
      </DialogTrigger>
      <DialogContent>
        <form
          className="flex flex-col gap-3"
          onSubmit={(e) => {
            e.preventDefault()
            const f = new FormData(e.currentTarget)
            receive.mutate({
              workspace: workspaceId,
              transfer: transfer.id,
              data: {
                product_id: String(f.get("product_id") ?? ""),
                code: String(f.get("code") ?? ""),
                warehouse_id: String(f.get("warehouse_id") ?? ""),
                quantity: String(f.get("quantity") ?? "").trim(),
              },
            })
          }}
        >
          <DialogHeader>
            <DialogTitle>
              {t("supply.receiveFrom", { code: transfer.from_lot.code })}
            </DialogTitle>
            <DialogDescription>
              {t("supply.receiveText", { quantity: transfer.quantity })}
            </DialogDescription>
          </DialogHeader>
          {transfer.from_lot.status === "recalled" ||
          transfer.from_lot.status === "quarantine" ? (
            <Notice
              variant="warning"
              title={
                transfer.from_lot.status === "recalled"
                  ? t("supplyWarn.recalled")
                  : t("supplyWarn.quarantine")
              }
            >
              {t("supplyWarn.receiveHint")}
            </Notice>
          ) : null}
          <Capped meta={products.data?.meta} />
          {products.isError ? (
            <LoadError
              error={products.error}
              onRetry={() => void products.refetch()}
            />
          ) : products.isSuccess && !eligibleProducts.length ? (
            <Notice variant="warning" title={t("supply.noReceivingProducts")} />
          ) : null}
          <Field
            id="rcv-product"
            label={t("lots.product")}
            errors={errors.product_id}
          >
            <select
              name="product_id"
              className={selectClass}
              defaultValue=""
              required
            >
              <option value="">{t("supply.chooseProduct")}</option>
              {eligibleProducts.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
          </Field>
          <Field
            id="rcv-code"
            label={t("supply.newLotCode")}
            errors={errors.code}
          >
            <Input name="code" required />
          </Field>
          <Capped meta={warehouses.data?.meta} />
          {warehouses.isError ? (
            <LoadError
              error={warehouses.error}
              onRetry={() => void warehouses.refetch()}
            />
          ) : warehouses.isSuccess && !warehouses.data.data.length ? (
            <Notice
              variant="warning"
              title={t("supply.noReceivingWarehouses")}
            />
          ) : null}
          <Field
            id="rcv-warehouse"
            label={t("stock.warehouse")}
            errors={errors.warehouse_id}
          >
            <select name="warehouse_id" className={selectClass} required>
              {warehouses.data?.data.map((w) => (
                <option key={w.id} value={w.id}>
                  {w.name}
                </option>
              ))}
            </select>
          </Field>
          <Field
            id="rcv-quantity"
            label={t("supply.quantity")}
            errors={errors.quantity}
          >
            <Input
              name="quantity"
              inputMode="decimal"
              defaultValue={transfer.quantity}
              required
            />
          </Field>
          <ApiError error={receive.error} fallback={t("common.error")} />
          <DialogFooter>
            <DialogClose render={<Button type="button" variant="outline" />}>
              {t("actions.cancel")}
            </DialogClose>
            <Button
              type="submit"
              disabled={
                receive.isPending ||
                !products.isSuccess ||
                !eligibleProducts.length ||
                !warehouses.isSuccess ||
                !warehouses.data.data.length
              }
            >
              {t("supply.receive")}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}
