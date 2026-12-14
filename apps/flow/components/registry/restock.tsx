"use client"

import { useState } from "react"
import { useQueries, useQueryClient } from "@tanstack/react-query"
import { useLocale, useTranslations } from "next-intl"
import { useRights } from "@verzo/api-client/rights"
import {
  stockMutate,
  stockSetLevels,
  getStockWithBinsQueryOptions,
  getStockWithBinsQueryKey,
} from "@verzo/api-client/endpoints/stock"
import {
  getAttentionPrioritiesQueryKey,
  getAttentionSummaryQueryKey,
} from "@verzo/api-client/endpoints/attention"
import type { StockWithBins } from "@verzo/api-client/model"
import { Button } from "@verzo/ui/components/button"
import {
  Dialog,
  DialogContent,
  DialogTitle,
  DialogDescription,
} from "@verzo/ui/components/dialog"
import { Notice } from "@verzo/ui/components/notice"
import { formatQty } from "@verzo/ui/lib/format"
import { useVoice } from "@verzo/voice/components/provider"
import { useWorkspace } from "@/lib/use-scene-data"
import { useSyncGuard } from "@/lib/use-sync-guard"

export type Product = { ref_id: string; label: string; minimum: string | null }
export function useStockAccess() {
  const { read, may } = useRights()
  const held = Boolean(useVoice().review)
  const enabled = read && may("stock.list") && !held
  return {
    set: enabled && may("stock.set_stock_levels"),
    add: enabled && may("stock.mutate"),
  }
}

function location(row: StockWithBins) {
  const wh = row.warehouse,
    bin = row.bin
  if (
    row.lot ||
    typeof wh?.id !== "string" ||
    typeof wh.name !== "string" ||
    (bin && typeof bin.id !== "string") ||
    (!bin && row.shelf)
  )
    return []
  return [
    {
      id: row.id,
      warehouse_id: wh.id,
      bin_id: bin?.id as string | undefined,
      name: [wh.name, bin?.bin_code, bin?.bin_name].filter(Boolean).join(" · "),
      level: row.stock_lvl,
      reserved: row.reserved,
    },
  ]
}
type Slot = ReturnType<typeof location>[number]
type Line = { product: Product; slot: Slot; value: string; key: string }
type Draft = { slot?: string; value?: string }
const field =
  "min-h-11 w-full min-w-0 rounded-lg border bg-background px-3 text-base"
export function Restock({
  products,
  close,
  updated,
}: {
  products: Product[]
  close: () => void
  updated: (ids: string[]) => void
}) {
  const t = useTranslations("scenes.stockEdit")
  const locale = useLocale()
  const qty = (v: string | number) => formatQty(String(v), locale)
  const ws = useWorkspace()
  const client = useQueryClient()
  const access = useStockAccess()
  const once = useSyncGuard()
  const [mode, setMode] = useState<"set" | "add">(access.set ? "set" : "add")
  const [draft, setDraft] = useState<Record<string, Draft>>({})
  const [reason, setReason] = useState(t("reasonDefault"))
  const [review, setReview] = useState<Line[] | null>(null)
  const [pending, setPending] = useState(false)
  const [saved, setSaved] = useState<string[]>([])
  const [failed, setFailed] = useState<string[]>([])
  const [uncertain, setUncertain] = useState(false)
  const [skipped, setSkipped] = useState<string[]>([])
  const remaining = products.filter(
    (p) => !saved.includes(p.ref_id) && !skipped.includes(p.ref_id)
  )
  const queries = useQueries({
    queries: remaining.map((p) =>
      getStockWithBinsQueryOptions(ws, p.ref_id, {
        query: {
          refetchOnMount: "always",
          refetchOnWindowFocus: false,
          enabled: access[mode] && !review,
        },
      })
    ),
  })
  const rows = remaining.map((product, i) => {
    const id = product.ref_id,
      q = queries[i]!
    const slots = (q.data?.data ?? []).flatMap(location)
    const choice = draft[id]
    const slot =
      slots.find((s) => s.id === choice?.slot) ??
      (!choice?.slot && slots.length === 1 ? slots[0] : undefined)
    const value = (choice?.value ?? "").trim().replace(",", ".")
    const valid =
      /^\d{1,13}(?:\.\d{1,2})?$/.test(value) &&
      Number(value) <= 1e12 &&
      (mode === "add"
        ? Number(value) > 0
        : Number(value) >= Number(slot?.reserved))
    return { id, product, q, slots, slot, value, valid }
  })
  const ready =
    access[mode] &&
    reason.trim() &&
    rows.length &&
    rows.every((r) => r.q.isSuccess && !r.q.isFetching && r.slot && r.valid)
  function confirm(lines: Line[]) {
    void once(async () => {
      if (!access[mode]) return
      setPending(true)
      try {
        const completed: string[] = [],
          errors: string[] = []
        let unknown = false
        // Sequential writes keep the review bounded even for large Stock Watch lists.
        for (const { product, slot, value, key } of lines) {
          const id = product.ref_id
          const place = {
            warehouse_id: slot.warehouse_id,
            bin_id: slot.bin_id,
            reason: reason.trim(),
          }
          try {
            if (mode === "set") {
              await stockSetLevels(ws, id, {
                warehouses: [
                  {
                    ...place,
                    stock_lvl: value,
                    expected_stock_lvl: slot.level,
                  },
                ],
              })
            } else {
              const response = await stockMutate(
                ws,
                id,
                { ...place, mutation_value: value },
                { headers: { "Idempotency-Key": key } }
              )
              if (response.after == null) {
                errors.push(id)
                continue
              }
            }
            completed.push(id)
          } catch (error) {
            const status = (error as { response?: { status?: number } })
              ?.response?.status
            if (!status || status >= 500) unknown = true
            errors.push(id)
          }
        }
        setSaved((prev) => [...prev, ...completed])
        setFailed(errors)
        setUncertain(unknown)
        // Retain the exact request and key for ambiguous additions.
        setReview(
          unknown && mode === "add"
            ? lines.filter((l) => errors.includes(l.product.ref_id))
            : null
        )
        updated(completed)
        await Promise.all(
          [
            ...lines.map((l) => getStockWithBinsQueryKey(ws, l.product.ref_id)),
            getAttentionSummaryQueryKey(ws),
            getAttentionPrioritiesQueryKey(ws),
          ].map((queryKey) => client.invalidateQueries({ queryKey }))
        )
      } finally {
        setPending(false)
      }
    })
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !pending) close()
      }}
    >
      <DialogContent
        showCloseButton={false}
        className="flex max-h-[min(90dvh,var(--flow-vh,90dvh))] flex-col gap-3 overflow-hidden sm:max-w-2xl"
      >
        <DialogTitle>
          {t("title", { count: products.length - skipped.length })}
        </DialogTitle>
        <div
          className="min-h-0 space-y-3 overflow-y-auto overscroll-contain p-1"
          key={review ? "review" : saved.length}
        >
          <DialogDescription>{t("hint")}</DialogDescription>
          {saved.length > 0 ? (
            <p role="status">{t("done", { count: saved.length })}</p>
          ) : null}
          {review && failed.length > 0 ? (
            <Notice
              variant="error"
              title={t(uncertain ? "unknown" : "failed", {
                count: failed.length,
              })}
            />
          ) : null}
          {remaining.length && !access[mode] ? (
            <Notice variant="error" title={t("blocked")} />
          ) : null}
          {remaining.length ? (
            <fieldset
              disabled={pending || !!review}
              className="flex flex-wrap gap-3"
            >
              {(["set", "add"] as const).map((m) =>
                access[m] ? (
                  <label className="flex min-h-11 items-center gap-2" key={m}>
                    <input
                      type="radio"
                      name="stock-mode"
                      checked={mode === m}
                      onChange={() => {
                        setMode(m)
                        setDraft({})
                      }}
                    />
                    {t(m)}
                  </label>
                ) : null
              )}
            </fieldset>
          ) : null}
          {review
            ? review.map(({ product, slot, value }) => (
                <div key={product.ref_id} className="border-t pt-2 break-words">
                  <strong>{product.label}</strong>
                  <p>{slot.name}</p>
                  <p>
                    {qty(slot.level)} →{" "}
                    {qty(
                      mode === "set"
                        ? value
                        : (Number(slot.level) + Number(value)).toFixed(2)
                    )}{" "}
                    ({mode === "add" ? "+" : ""}
                    {qty(
                      mode === "add"
                        ? value
                        : (Number(value) - Number(slot.level)).toFixed(2)
                    )}
                    )
                  </p>
                </div>
              ))
            : rows.map(({ id, product, q, slots, slot, value, valid }) => {
                const update = (part: Draft) =>
                  setDraft((d) => ({ ...d, [id]: { ...d[id], ...part } }))
                return (
                  <fieldset
                    key={id}
                    className="grid min-w-0 gap-2 border-t py-2 sm:grid-cols-2"
                  >
                    <legend className="max-w-full font-semibold break-words">
                      {product.label}
                    </legend>
                    {failed.includes(id) ? (
                      <p
                        role="alert"
                        className="text-destructive sm:col-span-2"
                      >
                        {t(uncertain ? "unknown" : "failed", { count: 1 })}
                      </p>
                    ) : null}
                    {remaining.length > 1 &&
                    (q.isError || (!q.isFetching && !slots.length)) ? (
                      <Button
                        className="min-h-11 sm:col-span-2"
                        variant="ghost"
                        onClick={() => {
                          setSkipped((prev) => [...prev, id])
                          setFailed((prev) => prev.filter((f) => f !== id))
                        }}
                      >
                        {t("skip")}
                      </Button>
                    ) : null}
                    {q.isError ? (
                      <Button
                        variant="outline"
                        onClick={() => void q.refetch()}
                      >
                        {t("retry")}
                      </Button>
                    ) : q.isFetching ? (
                      <span role="status">{t("loading")}</span>
                    ) : !slots.length ? (
                      <p>{t("noSlot")}</p>
                    ) : (
                      <>
                        <label className="min-w-0">
                          {t("location")}
                          <select
                            className={field}
                            value={slot?.id ?? ""}
                            onChange={(e) =>
                              update({ slot: e.target.value, value: "" })
                            }
                          >
                            <option value="" disabled>
                              {t("choose")}
                            </option>
                            {slots.map((s) => (
                              <option value={s.id} key={s.id}>
                                {s.name}
                              </option>
                            ))}
                          </select>
                        </label>
                        <label>
                          {t(mode)}
                          <input
                            inputMode="decimal"
                            className={field}
                            disabled={!slot}
                            value={draft[id]?.value ?? ""}
                            aria-invalid={!!value && !valid}
                            onChange={(e) => update({ value: e.target.value })}
                          />
                        </label>
                        {slot ? (
                          <p className="text-sm text-muted-foreground sm:col-span-2">
                            {t("levels", {
                              level: qty(slot.level),
                              reserved: qty(slot.reserved),
                              available: qty(
                                (
                                  Number(slot.level) - Number(slot.reserved)
                                ).toFixed(2)
                              ),
                              minimum:
                                product.minimum === null
                                  ? "—"
                                  : qty(product.minimum),
                            })}
                          </p>
                        ) : null}
                        {value && !valid ? (
                          <p role="alert" className="sm:col-span-2">
                            {t("invalid")}
                          </p>
                        ) : null}
                      </>
                    )}
                  </fieldset>
                )
              })}
          {remaining.length ? (
            <label>
              {t("reason")}
              <input
                className={field}
                value={reason}
                disabled={!!review}
                maxLength={255}
                onChange={(e) => setReason(e.target.value)}
              />
            </label>
          ) : null}
        </div>
        <div className="flex flex-wrap justify-end gap-2">
          <Button
            variant="outline"
            className="min-h-11"
            disabled={pending}
            onClick={close}
          >
            {t(remaining.length ? "cancel" : "close")}
          </Button>
          {review ? (
            <>
              {!uncertain ? (
                <Button
                  variant="outline"
                  className="min-h-11"
                  disabled={pending}
                  onClick={() => setReview(null)}
                >
                  {t("edit")}
                </Button>
              ) : null}
              <Button
                className="min-h-11"
                disabled={pending || !access[mode]}
                onClick={() => confirm(review)}
              >
                {t(uncertain ? "retry" : "confirm")}
              </Button>
            </>
          ) : remaining.length ? (
            <Button
              className="min-h-11"
              disabled={!ready || pending}
              onClick={() => {
                setUncertain(false)
                setReview(
                  rows.map((r) => ({
                    product: r.product,
                    slot: r.slot!,
                    value: r.value,
                    key: crypto.randomUUID(),
                  }))
                )
              }}
            >
              {t("review")}
            </Button>
          ) : null}
        </div>
      </DialogContent>
    </Dialog>
  )
}
