"use client"

import { useCallback, useEffect } from "react"
import { X } from "lucide-react"
import { taskStore } from "@/lib/task-store"
import { useTranslations } from "next-intl"

import { useSession } from "@sayla/api-client/auth"
import { useStockWithBins } from "@sayla/api-client/endpoints/stock"
import { Button } from "@sayla/ui/components/button"
import { useVoice } from "@sayla/voice/components/provider"
import { ReviewTitle } from "@sayla/voice/components/review-details"
import type { VoiceOutcome, VoiceReview } from "@sayla/voice/lib/client-contract"
import { receiptOf, slotKey, stockAt, type ReadBack } from "@sayla/voice/lib/task"
import { stockLevels } from "@/lib/proposed"
import { useOnceIntent } from "@/lib/use-once-intent"
import { useTakeFocus } from "@/lib/use-take-focus"

/**
 * What the approved action did, only from the server: previous values from the review's snapshot,
 * new values from the API's answer or a read of the record after the write. Never the proposal
 * as "New": a slot the server has not confirmed shows what was approved, labelled "Approved".
 */
export function Receipt({
  review,
  outcome,
}: {
  review: VoiceReview
  outcome: VoiceOutcome
}) {
  const t = useTranslations("task.receipt")
  const errors = useTranslations("voice.requestErrors")
  const more = useTranslations("voice.results")
  const voice = useVoice()
  const check = useOnceIntent(review.ticket)
  // The approve button this replaces is gone: focus follows to the receipt (SW4).
  const heading = useTakeFocus<HTMLHeadingElement>(review.ticket)
  const workspace = useSession((s) => s.workspaceId) ?? ""
  const plan = receiptOf(review, outcome, undefined)
  const product = plan.readBack?.product ?? ""
  // Read after the write; never cached from before it.
  const read = useStockWithBins(workspace, product, {
    query: { enabled: Boolean(product && workspace), staleTime: 0, gcTime: 0 },
  })
  // A failed (re)read drops what an earlier read said: never shown as current.
  const rows = read.isError ? undefined : read.data?.data
  const readBack: ReadBack | undefined = rows
    ? Object.fromEntries(
        plan.rows.flatMap(({ slot }) =>
          slot
            ? [[slotKey(slot.warehouse, slot.bin), stockAt(rows, slot.warehouse, slot.bin)]]
            : []
        )
      )
    : undefined
  const receipt = receiptOf(review, outcome, readBack)
  const task = useTranslations("task")
  const close = useCallback(() => {
    const current = taskStore.getState()
    if (current.decided?.ticket !== review.ticket || current.result?.status !== "completed") return
    taskStore.setState({ hiddenReceipt: review.ticket })
  }, [review.ticket])
  useEffect(() => {
    if (receipt.status !== "completed") return
    const timer = setTimeout(close, 30_000)
    return () => clearTimeout(timer)
  }, [close, receipt.status])
  const levels = stockLevels(review)
  const approved = (slot?: { warehouse: string }) => {
    const level = slot && levels.find((l) => l.warehouse === slot.warehouse)
    return level ? t("approved", { value: level.total }) : null
  }
  const reason = outcome.reason && errors.has(outcome.reason) ? errors(outcome.reason) : null
  const thing = receipt.status === "completed" ? receipt.record : null
  return (
    <section
      aria-labelledby="flow-receipt-title"
      data-receipt={receipt.status}
      // The action id stays out of sight (no raw codes on screen); support can still read it.
      data-reference={receipt.reference ?? undefined}
      className="relative flex min-w-0 flex-col gap-3 rounded-2xl border border-(--gold) p-4"
    >
      <h2
        ref={heading}
        tabIndex={-1}
        id="flow-receipt-title"
        className="pr-10 text-sm font-semibold uppercase"
      >
        {t(`title.${receipt.status}`)}
      </h2>
      {receipt.status === "completed" ? (
        <Button
          type="button"
          variant="ghost"
          size="icon"
          aria-label={task("dismiss")}
          className="absolute top-1 right-1 size-11"
          onClick={close}
        >
          <X aria-hidden />
        </Button>
      ) : null}
      {/* What changed, on the thing that changed: only values the server confirmed. */}
      {thing
        ? receipt.rows.map((row, i) =>
            row.before !== null && row.after !== null ? (
              <p key={i} data-receipt-summary className="text-base">
                {t("summary", {
                  thing,
                  place: row.label || "none",
                  after: row.after,
                  before: row.before,
                })}
              </p>
            ) : null
          )
        : null}
      {/* P5: the sentence says it; the record of what ran folds away (Keep Flow simple). */}
      {/* …but stays open when it needs the person: a value it could not confirm, or not done. */}
      <details
        className="text-sm"
        open={receipt.status !== "completed" || receipt.rows.some((row) => row.after == null)}
      >
        <summary className="min-h-11 cursor-pointer content-center text-muted-foreground">
          {more("moreDetails")}
        </summary>
      <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-1 text-sm">
        <dt className="text-muted-foreground">{t("operation")}</dt>
        <dd className="break-words">
          <ReviewTitle review={review} />
        </dd>
        {receipt.record ? (
          <>
            <dt className="text-muted-foreground">{t("record")}</dt>
            <dd className="break-words">{receipt.record}</dd>
          </>
        ) : null}
        {receipt.rows.map((row, i) => (
          <div key={i} className="contents" data-receipt-row>
            <dt className="text-muted-foreground">
              {t("previous")}
              {row.label ? ` · ${row.label}` : null}
            </dt>
            <dd>{row.before ?? "—"}</dd>
            <dt className="text-muted-foreground">{t("new")}</dt>
            <dd data-receipt-new>
              {row.after ??
                (receipt.readBack && (read.isError || readBack) ? (
                  <span className="flex flex-wrap items-center gap-2">
                    {/* Read but that slot was not in it: unknown, never an invented value. */}
                    {t(read.isError ? "readFailed" : "unconfirmed")}
                    <Button
                      variant="outline"
                      size="sm"
                      className="min-h-11"
                      onClick={() => void read.refetch()}
                    >
                      {t("refresh")}
                    </Button>
                  </span>
                ) : receipt.readBack ? (
                  t("reading")
                ) : (
                  // Outcome unknown: what was approved, labelled as such (P6-5). A refused write
                  // ("not done") keeps "—": nothing new was written.
                  ((receipt.status === "unknown" ? approved(row.slot) : null) ?? "—")
                ))}
            </dd>
          </div>
        ))}
        <dt className="text-muted-foreground">{t("status")}</dt>
        <dd>{t(`statuses.${receipt.status}`)}</dd>
      </dl>
      </details>
      {reason ? <p className="text-sm">{reason}</p> : null}
      {receipt.status === "unknown" ? (
        <div className="flex flex-wrap items-center gap-2">
          <p className="mr-auto text-sm">{t("unknownText")}</p>
          {/* A status question to Verzo; the write itself is never sent again. */}
          {voice.connected ? (
            <Button
              variant="outline"
              className="min-h-11"
              disabled={check.pending}
              aria-busy={check.pending}
              onClick={() => void check.send(t("checkMessage"))}
            >
              {t("check")}
            </Button>
          ) : null}
        </div>
      ) : null}
      {outcome.links?.length ? (
        <nav aria-label={t("next")} className="flex flex-wrap gap-2">
          {outcome.links.map((link) => (
            <a
              key={link.href}
              href={voice.resolveHref(link.href)}
              target="_blank"
              rel="noopener noreferrer"
              className="text-sm underline"
            >
              {link.label ?? link.href}
            </a>
          ))}
        </nav>
      ) : null}
    </section>
  )
}

