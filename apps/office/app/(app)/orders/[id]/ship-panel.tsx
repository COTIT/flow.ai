"use client"

import * as React from "react"
import { useFormatter, useLocale, useTranslations } from "next-intl"
import { useQueryClient } from "@tanstack/react-query"

import { useSession } from "@verzo/api-client/auth"
import { filesGet } from "@verzo/api-client/endpoints/files"
import {
  getShipmentsListQueryKey,
  useShipmentsBuyLabel,
  useShipmentsList,
  useShipmentsRefreshTracking,
  useShipmentsVoidLabel,
} from "@verzo/api-client/endpoints/shipments"
import { useShippingQuote } from "@verzo/api-client/endpoints/shipping"
import type {
  OrderResource,
  ShipmentResource,
  ShippingQuote,
} from "@verzo/api-client/model"
import { ApiError, fieldErrors } from "@verzo/ui/components/api-error"
import { Badge } from "@verzo/ui/components/badge"
import { Button } from "@verzo/ui/components/button"
import { ConfirmDialog } from "@verzo/ui/components/confirm-dialog"
import { Notice } from "@verzo/ui/components/notice"
import { Skeleton } from "@verzo/ui/components/skeleton"
import { formatMoney } from "@verzo/ui/lib/money"
import { StatusBadge } from "@/components/status-badge"
import { Done, LoadError, useDone } from "@/components/states"
import { useCan } from "@/lib/can"
import { useIdempotencyKey } from "@/lib/idempotency"
import { buyAgain, buyPending, safeFileUrl, trackingTone } from "@/lib/shipping"

/**
 * The order's carrier label (docs/api/shipping.md): rates with the server's pick, one Buy label,
 * then print, tracking and void. Every figure and rule comes from the API.
 */
export function ShipPanel({
  order,
  onChange,
}: {
  order: OrderResource
  onChange: () => void
}) {
  const t = useTranslations()
  const workspaceId = useSession((s) => s.workspaceId) ?? ""
  const queryClient = useQueryClient()
  const mayQuote = useCan("shipment.create")
  const shipments = useShipmentsList(workspaceId, order.id, undefined, {
    query: { enabled: Boolean(workspaceId) },
  })
  const refreshAll = () => {
    void queryClient.invalidateQueries({
      queryKey: getShipmentsListQueryKey(workspaceId, order.id),
    })
    onChange()
  }
  if (shipments.isPending)
    return <Skeleton className="h-[22px] w-2/3" />
  if (shipments.isError)
    return (
      <LoadError
        error={shipments.error}
        onRetry={() => void shipments.refetch()}
      />
    )
  const labelled = shipments.data.data.find(
    (s) => s.label?.status === "purchased"
  )
  if (labelled)
    return <Bought order={order} shipment={labelled} onChange={refreshAll} />
  if (order.status !== "open" || !mayQuote)
    return <Notice title={t("shipping.nothingToShip")} />
  return <Quote order={order} onChange={refreshAll} />
}

function Quote({
  order,
  onChange,
}: {
  order: OrderResource
  onChange: () => void
}) {
  const t = useTranslations()
  const locale = useLocale()
  const workspaceId = useSession((s) => s.workspaceId) ?? ""
  const done = useDone()
  const [picked, setPicked] = React.useState<string>()
  const buyKey = useIdempotencyKey()
  const quote = useShippingQuote({
    mutation: {
      onMutate: done.clear,
      onSuccess: (r) => setPicked(r.data.recommended_rate_id ?? undefined),
    },
  })
  const buy = useShipmentsBuyLabel({
    mutation: {
      onSuccess: () => {
        done.show(t("done.order.labelBought"))
        onChange()
      },
      onSettled: (_d, e) => buyKey.settle(e),
    },
    request: buyKey.request,
  })
  const q: ShippingQuote | undefined = quote.data?.data
  const money = (minor: number, currency: string) =>
    formatMoney(minor, order.decimals, currency, locale)
  const getRates = () => {
    buy.reset()
    quote.mutate({ workspace: workspaceId, order: order.id, data: {} })
  }
  const codes = {
    stale_document: t("shipping.quoteChanged"),
  }

  return (
    <div className="flex flex-col gap-3" data-testid="ship-quote">
      <Done message={done.message} />
      {!q ? (
        <>
          <p className="text-[13px]">{t("shipping.intro")}</p>
          <Button
            variant="outline"
            className="w-full"
            disabled={quote.isPending}
            onClick={getRates}
          >
            {quote.isPending ? t("shipping.gettingRates") : t("shipping.getRates")}
          </Button>
        </>
      ) : (
        <>
          {q.address.ok ? null : (
            <Notice variant="warning" title={t("shipping.addressCheck")}>
              <ul className="list-disc pl-5">
                {q.address.messages.map((m) => (
                  <li key={m}>{m}</li>
                ))}
              </ul>
            </Notice>
          )}
          {q.rates.length === 0 ? (
            <Notice variant="warning" title={t("shipping.noRates")} />
          ) : (
            <fieldset className="flex flex-col gap-2">
              <legend className="sr-only">{t("shipping.rates")}</legend>
              {q.rates.map((r) => (
                <label
                  key={r.id}
                  className="flex min-h-11 cursor-pointer items-center gap-3 rounded-[10px] border border-(--hair) px-3 py-2 text-[13px] has-checked:border-primary"
                >
                  <input
                    type="radio"
                    name="rate"
                    value={r.id}
                    checked={picked === r.id}
                    onChange={() => setPicked(r.id)}
                    className="size-4"
                  />
                  <span className="min-w-0 flex-1">
                    <span className="block font-semibold">
                      {r.carrier} · {r.service}
                    </span>
                    <span className="block text-muted-foreground">
                      {r.delivery_days == null
                        ? t("shipping.daysUnknown")
                        : t("shipping.days", { count: r.delivery_days })}
                      {r.eligible ? "" : ` · ${t("shipping.slowerThanPromised")}`}
                    </span>
                  </span>
                  {r.id === q.recommended_rate_id ? (
                    <Badge variant="teal">{t("shipping.recommended")}</Badge>
                  ) : null}
                  <span className="font-semibold tabular-nums">
                    {money(r.rate_minor, r.currency)}
                  </span>
                </label>
              ))}
            </fieldset>
          )}
          <p className="flex justify-between text-[13px]">
            <span className="text-muted-foreground">{t("shipping.charged")}</span>
            <span className="tabular-nums">
              {money(q.charged_net, order.currency)}
            </span>
          </p>
          {q.margin_minor == null ? null : (
            <p className="flex justify-between text-[13px]" data-testid="ship-margin">
              <span className="text-muted-foreground">{t("shipping.margin")}</span>
              <span className="font-semibold tabular-nums">
                {money(q.margin_minor, order.currency)}
              </span>
            </p>
          )}
          {buyAgain(buy.error) ? (
            <Notice variant="warning" title={t("shipping.noPostage")} />
          ) : null}
          {buyPending(buy.error) ? (
            <Notice variant="warning" title={t("shipping.pending")}>
              {apiMessage(buy.error)}
            </Notice>
          ) : null}
          <Button
            size="lg"
            className="w-full"
            disabled={!picked || buy.isPending || (!!buy.error && !buyAgain(buy.error))}
            onClick={() =>
              buy.mutate({
                workspace: workspaceId,
                order: order.id,
                shipment: q.shipment_id,
                data: {
                  client_ref: buyKey.request.headers["Idempotency-Key"],
                  expected_version: q.shipment_version,
                  payload: {
                    quote_rate_id: picked,
                    accounting_date: q.post_review.accounting_date,
                    review_fingerprint: q.post_review.review_fingerprint,
                  },
                },
              })
            }
          >
            {buy.isPending
              ? t("shipping.buying")
              : buy.error && buyAgain(buy.error)
                ? t("shipping.buyAgain")
                : t("shipping.buy")}
          </Button>
          {/* Any other failed buy may still have bought postage: get fresh rates rather than buy twice. */}
          {buy.error && !buyAgain(buy.error) ? (
            <Button variant="outline" className="w-full" onClick={getRates}>
              {t("shipping.getRatesAgain")}
            </Button>
          ) : null}
        </>
      )}
      <ApiError
        error={
          buyAgain(buy.error) || buyPending(buy.error)
            ? quote.error
            : (buy.error ?? quote.error)
        }
        fallback={t("common.error")}
        codes={codes}
      />
      {/* What blocks the label (missing weight, HS code, address) comes per field on a 422. */}
      {quote.error && !buy.error ? (
        <ul className="list-disc pl-5 text-[13px]" data-testid="ship-blockers">
          {Object.values(fieldErrors(quote.error))
            .flat()
            // The alert above already says the first one.
            .filter((m) => m !== apiMessage(quote.error))
            .map((m) => (
              <li key={m}>{m}</li>
            ))}
        </ul>
      ) : null}
    </div>
  )
}

/** The API's own sentence on a failed call, if it sent one. */
function apiMessage(error: unknown) {
  return (error as { response?: { data?: { message?: string } } } | null)
    ?.response?.data?.message
}

function Bought({
  order,
  shipment,
  onChange,
}: {
  order: OrderResource
  shipment: ShipmentResource
  onChange: () => void
}) {
  const t = useTranslations()
  const locale = useLocale()
  const format = useFormatter()
  const workspaceId = useSession((s) => s.workspaceId) ?? ""
  const mayVoid = useCan("shipment.cancel")
  const done = useDone()
  const [ask, setAsk] = React.useState(false)
  const [fileError, setFileError] = React.useState<unknown>(null)
  const voidKey = useIdempotencyKey()
  const vars = { workspace: workspaceId, order: order.id, shipment: shipment.id }
  const refresh = useShipmentsRefreshTracking({
    mutation: { onMutate: done.clear, onSuccess: onChange },
  })
  const voidLabel = useShipmentsVoidLabel({
    mutation: {
      onMutate: done.clear,
      onSuccess: () => {
        setAsk(false)
        done.show(t("done.order.labelVoided"))
        onChange()
      },
      onSettled: (_d, e) => voidKey.settle(e),
    },
    request: voidKey.request,
  })
  const label = shipment.label!
  const tracking = shipment.tracking
  const status = (s: string) =>
    t.has(`shipping.statuses.${s}`) ? t(`shipping.statuses.${s}`) : s
  const when = (iso: string) =>
    new Intl.DateTimeFormat(locale, {
      dateStyle: "medium",
      timeStyle: "short",
    }).format(new Date(iso))
  // A signed URL lasts minutes, so it is fetched on click; the tab opens first so no popup blocker stops it.
  const print = async (file: string) => {
    setFileError(null)
    const tab = window.open("", "_blank")
    try {
      const r = await filesGet(workspaceId, file)
      const url = safeFileUrl(r.data.file_path)
      if (url && tab) tab.location.href = url
      else tab?.close()
    } catch (e) {
      tab?.close()
      setFileError(e)
    }
  }
  const exception = tracking && trackingTone(tracking.status) === "red"

  return (
    <div className="flex flex-col gap-3" data-testid="ship-label">
      <Done message={done.message} />
      {tracking?.status === "delivered" ? (
        <Notice variant="success" title={t("shipping.delivered")} />
      ) : null}
      {exception ? (
        <Notice variant="error" title={t("shipping.exception")}>
          {tracking.status_detail ? status(tracking.status_detail) : status(tracking.status)}
        </Notice>
      ) : null}
      {tracking?.stale ? (
        <Notice variant="warning" title={t("shipping.stale")} />
      ) : null}
      <p className="flex items-center justify-between gap-3 text-[13px]">
        <span className="font-semibold">
          {label.carrier} · {label.service}
        </span>
        <span className="tabular-nums">
          {formatMoney(label.rate_minor, order.decimals, label.currency, locale)}
        </span>
      </p>
      {label.tracking_code ? (
        <p className="flex items-center justify-between gap-3 text-[13px]">
          <span className="text-muted-foreground">{t("shipping.trackingCode")}</span>
          {safeFileUrl(label.public_url) ? (
            <a
              href={safeFileUrl(label.public_url)!}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center font-mono break-all underline-offset-4 hover:underline max-md:min-h-11"
            >
              {label.tracking_code}
            </a>
          ) : (
            <span className="font-mono break-all">{label.tracking_code}</span>
          )}
        </p>
      ) : null}
      <div className="grid grid-cols-2 gap-2">
        {label.label_pdf_file_id ? (
          <Button variant="outline" onClick={() => void print(label.label_pdf_file_id!)}>
            {t("shipping.printPdf")}
          </Button>
        ) : null}
        {label.label_zpl_file_id ? (
          <Button variant="outline" onClick={() => void print(label.label_zpl_file_id!)}>
            {t("shipping.printZpl")}
          </Button>
        ) : null}
      </div>
      <ApiError error={fileError} fallback={t("shipping.fileError")} />

      <div className="flex items-center justify-between gap-3 border-t border-(--hair) pt-3">
        {tracking ? (
          <StatusBadge
            status={tracking.status}
            label={status(tracking.status)}
            tone={trackingTone(tracking.status)}
          />
        ) : (
          <span className="text-[13px] text-muted-foreground">
            {t("shipping.noTracking")}
          </span>
        )}
        <span className="text-xs text-muted-foreground" data-testid="ship-updated">
          {tracking?.updated_at
            ? t("shipping.updated", {
                ago: format.relativeTime(new Date(tracking.updated_at)),
              })
            : t("shipping.notUpdated")}
        </span>
      </div>
      {tracking?.events.length ? (
        <ol className="flex flex-col gap-2 text-[13px]" aria-label={t("shipping.timeline")}>
          {tracking.events.map((e) => (
            <li
              key={`${e.occurred_at}-${e.status}-${e.message}`}
              className="flex flex-col border-l-2 border-(--hair) pl-3"
            >
              <span className="font-medium">{e.message}</span>
              <span className="text-xs text-muted-foreground">
                {when(e.occurred_at)}
                {[e.city, e.country].filter(Boolean).length
                  ? ` · ${[e.city, e.country].filter(Boolean).join(", ")}`
                  : ""}
              </span>
            </li>
          ))}
        </ol>
      ) : null}
      <Button
        variant="outline"
        className="w-full"
        disabled={refresh.isPending}
        onClick={() => refresh.mutate(vars)}
      >
        {refresh.isPending ? t("shipping.refreshing") : t("shipping.refresh")}
      </Button>
      <ApiError error={refresh.error} fallback={t("common.error")} />
      {mayVoid ? (
        <Button
          variant="outline"
          className="w-full text-(--tone-error)"
          disabled={voidLabel.isPending}
          onClick={() => {
            voidLabel.reset()
            setAsk(true)
          }}
        >
          {t("shipping.void")}
        </Button>
      ) : null}
      <ConfirmDialog
        open={ask}
        onOpenChange={setAsk}
        title={t("shipping.voidTitle", { number: order.number })}
        description={t("shipping.voidText")}
        confirm={t("shipping.void")}
        cancel={t("actions.cancel")}
        disabled={voidLabel.isPending}
        onConfirm={() =>
          voidLabel.mutate({
            ...vars,
            data: {
              client_ref: voidKey.request.headers["Idempotency-Key"],
              expected_version: shipment.version,
              payload: {},
            },
          })
        }
      />
      <ApiError
        error={voidLabel.error}
        fallback={t("common.error")}
        codes={{ stale_document: t("shipping.quoteChanged") }}
      />
    </div>
  )
}
