"use client"

import { useId, useState } from "react"
import { useTranslations } from "next-intl"

import { Button } from "@sayla/ui/components/button"
import { Input } from "@sayla/ui/components/input"
import { useVoice } from "@sayla/voice/components/provider"
import { clarifyOf } from "@sayla/voice/lib/task"
import { isBlankMessage } from "@sayla/voice/lib/blank"
import type { Candidate, Questions } from "@sayla/voice/lib/questions"
import { useTakeFocus } from "@/lib/use-take-focus"
import { flowStore } from "@/lib/flow-store"
import { useOnceIntent } from "@/lib/use-once-intent"

const TYPES = ["choose", "set", "add", "remove"] as const
type Kind = (typeof TYPES)[number]

export function Clarify() {
  const voice = useVoice()
  if (!voice.connected || voice.review) return null
  if (voice.questions)
    return <QuestionCard key={voice.questions.requestId} {...voice.questions} />
  const choice = clarifyOf(voice.messages)
  return choice ? <StockChoice key={choice.resultId} choice={choice} /> : null
}

function QuestionCard({ requestId, items }: Questions) {
  const t = useTranslations("task.clarify")
  const labels = useTranslations()
  const voice = useVoice()
  const answer = useOnceIntent(requestId)
  const [index, setIndex] = useState(0)
  const [answers, setAnswers] = useState(() =>
    items.map(() => ({ picked: "", text: "" }))
  )
  const id = useId()
  const title = useTakeFocus<HTMLLegendElement>(index + 1)
  const item = items[index]!
  const current = answers[index]!
  const last = index === items.length - 1
  const choices = {
    stock_change: [
      "task.clarify.types.set",
      "task.clarify.types.add",
      "task.clarify.types.remove",
    ],
    date_range: [
      "scenes.period.today",
      "scenes.period.this_week",
      "scenes.period.this_month",
    ],
    output: ["scenes.showTable", "scenes.showChart", "voice.reports.summary"],
    setup: [
      "task.clarify.easyPost",
      "voice.pages.app_keys.name",
      "voice.pages.payment_setup.name",
    ],
  }
  const options: Candidate[] = item.choices
    ? choices[item.choices].map((id) => ({
        id,
        label: labels(id),
        detail: null,
      }))
    : item.rows
  const busy = voice.busy || answer.pending
  const update = (picked: string, text: string) =>
    setAnswers(answers.map((old, i) => (i === index ? { picked, text } : old)))
  return (
    <form
      aria-labelledby={id}
      className="flex min-w-0 flex-col gap-3 rounded-2xl border border-(--gold) p-4"
      onSubmit={(e) => {
        e.preventDefault()
        if (busy || isBlankMessage(current.text)) return
        if (!last) return setIndex(index + 1)
        const selected = items.flatMap(({ resource, rows }, i) => {
          const row = rows.find((r) => r.id === answers[i]!.picked)
          return resource && row
            ? [{ type: resource.slice(0, -1), ids: [row.id] }]
            : []
        })
        if (selected.length === 1)
          flowStore.getState().setSelected(selected[0]!)
        void answer.send(
          answers
            .map(({ text }, i) =>
              items.length > 1 ? `${i + 1}. ${text.trim()}` : text.trim()
            )
            .join("\n")
        )
      }}
    >
      <fieldset
        key={index}
        disabled={busy}
        className="flex min-w-0 flex-col gap-2"
      >
        <legend
          ref={title}
          tabIndex={-1}
          id={id}
          className="mb-2 w-full text-base font-semibold break-words"
        >
          <span
            className="block text-xs font-medium text-muted-foreground"
            aria-live="polite"
          >
            {t("progress", { current: index + 1, total: items.length })}
          </span>
          {item.question}
        </legend>
        {options.map((row) => {
          const label = row.detail ? `${row.label} (${row.detail})` : row.label
          return (
            <label
              key={row.id}
              className="flex min-h-11 cursor-pointer items-center gap-3 rounded-xl border p-2 has-checked:border-(--gold) has-focus-visible:ring-2"
            >
              <input
                type="radio"
                name={id}
                value={row.id}
                checked={current.picked === row.id}
                onChange={() => update(row.id, label)}
              />
              <span className="min-w-0 break-words">
                {label}
                {row.evidence ? (
                  <span className="block text-xs text-muted-foreground">
                    <strong>{t("recommended")}</strong> ·{" "}
                    {t(`evidence.${row.evidence}`, {
                      words: row.matched ?? "",
                    })}
                  </span>
                ) : null}
              </span>
            </label>
          )
        })}
        <label className="flex flex-col gap-1 text-sm">
          {t(options.length ? "other" : "answer")}
          <Input
            className="min-h-11"
            maxLength={500}
            value={current.picked ? "" : current.text}
            onChange={(e) => update("", e.target.value)}
          />
        </label>
      </fieldset>
      <div className="flex flex-wrap items-center gap-2">
        {index ? (
          <Button
            type="button"
            variant="outline"
            className="min-h-11"
            disabled={busy}
            onClick={() => setIndex(index - 1)}
          >
            {t("back")}
          </Button>
        ) : null}
        <Button
          type="submit"
          className="ml-auto min-h-11"
          aria-busy={answer.pending}
          disabled={busy || isBlankMessage(current.text)}
        >
          {t(last ? "submit" : "next")}
        </Button>
      </div>
    </form>
  )
}

/**
 * Sayla asked which product: pick it from the answer's own records, and say how stock should
 * change. Set total maps to setting levels, Add/Remove to a stock change; Sayla still proposes
 * the exact change for review. Only words and the record id leave this card.
 */
function StockChoice({
  choice,
}: {
  choice: NonNullable<ReturnType<typeof clarifyOf>>
}) {
  const t = useTranslations("task.clarify")
  const voice = useVoice()
  const [picked, setPicked] = useState<string | null>(null)
  const [kind, setKind] = useState<Kind>("choose")
  const [quantity, setQuantity] = useState("")
  const id = useId()
  const answer = useOnceIntent(choice.resultId)
  const row = choice.rows.find((r) => r.id === picked)
  const amount = Number(quantity)
  const valid =
    Boolean(row) &&
    (kind === "choose" ||
      (/^\d{1,7}$/.test(quantity) && (kind === "set" || amount > 0)))
  return (
    <form
      aria-labelledby="flow-clarify-title"
      className="flex min-w-0 flex-col gap-3 rounded-2xl border border-(--gold) p-4"
      onSubmit={(e) => {
        e.preventDefault()
        if (!row || !valid || voice.busy || answer.pending) return
        const product = row.detail ? `${row.label} (${row.detail})` : row.label
        flowStore.getState().setSelected({ type: "product", ids: [row.id] })
        void answer.send(t(`say.${kind}`, { product, quantity: amount }))
      }}
    >
      <fieldset className="flex min-w-0 flex-col gap-2">
        <legend
          id="flow-clarify-title"
          className="mb-2 text-sm font-semibold uppercase"
        >
          {t("title")}
        </legend>
        {choice.rows.map((r) => (
          <label
            key={r.id}
            className="flex min-h-11 cursor-pointer items-center gap-3 rounded-xl border p-2 has-checked:border-(--gold)"
          >
            <input
              type="radio"
              name="flow-clarify-product"
              value={r.id}
              checked={picked === r.id}
              onChange={() => setPicked(r.id)}
            />
            <span className="min-w-0 flex-1 break-words">{r.label}</span>
            {r.detail ? (
              <span className="text-xs text-muted-foreground">{r.detail}</span>
            ) : null}
          </label>
        ))}
      </fieldset>
      <div className="flex min-w-0 flex-wrap items-end gap-3">
        <div className="flex min-w-0 flex-col gap-1 text-sm">
          {/* Named by its own label only, never by its options' text. */}
          <label htmlFor={`${id}-type`}>{t("type")}</label>
          <select
            id={`${id}-type`}
            value={kind}
            onChange={(e) => setKind(e.target.value as Kind)}
            className="min-h-11 rounded-md border bg-background px-2"
          >
            {TYPES.map((type) => (
              <option key={type} value={type}>
                {t(`types.${type}`)}
              </option>
            ))}
          </select>
        </div>
        {kind !== "choose" ? (
          <div className="flex min-w-0 flex-col gap-1 text-sm">
            <label htmlFor={`${id}-quantity`}>{t("quantity")}</label>
            <Input
              id={`${id}-quantity`}
              inputMode="numeric"
              pattern="\d*"
              aria-describedby={`${id}-hint`}
              value={quantity}
              onChange={(e) => setQuantity(e.target.value.trim())}
              className="min-h-11 w-32"
            />
            <span id={`${id}-hint`} className="text-xs text-muted-foreground">
              {t("quantityHint")}
            </span>
          </div>
        ) : null}
        <Button
          type="submit"
          className="ml-auto min-h-11"
          disabled={!valid || voice.busy || answer.pending}
          aria-busy={answer.pending}
        >
          {kind === "choose" ? t("continue") : t("prepare")}
        </Button>
      </div>
    </form>
  )
}
