"use client"

import { useEffect, useState } from "react"
import { useTranslations } from "next-intl"

import { useVoice } from "@sayla/voice/components/provider"
import { currentAnswer } from "@/lib/current-answer"
import { flowStore, useFlow } from "@/lib/flow-store"
import { useTask } from "@/lib/task-store"
import { BatchReview } from "./batch-review"
import { Clarify } from "./clarify"
import { Expired } from "./expired"
import { Receipt } from "./receipt"
import { ResultsList, ReviewPanel } from "./results"
import { Withdrawn } from "./withdrawn"

/**
 * The task scene; the orb stays compact. A choice Sayla asked for, the action to approve (a
 * replaced proposal shown as never sent), then its receipt in the same place, then the results.
 */
export function ApprovalScene() {
  const t = useTranslations("flow.chat")
  const voice = useVoice()
  const focus = useFlow((s) => s.resultFocus)
  const decided = useTask((s) => s.decided)
  const result = useTask((s) => s.result)
  const hiddenReceipt = useTask((s) => s.hiddenReceipt)
  const withdrawn = useTask((s) => s.withdrawn)
  const { result: latest } = currentAnswer(voice.messages)
  // An explicit Show all from history opens that snapshot until the next request.
  const [opened] = useState({ focus, latest: latest?.id })
  const selected = opened.focus && opened.latest === latest?.id
    ? voice.messages.find((row) => row.role === "result" && row.id === opened.focus)
    : latest
  const results = selected ? [selected] : []
  // Opened by its address with nothing left to show (e.g. a reload ended the conversation):
  // home instead of an empty scene; replaced, so Back never returns to it.
  const live = voice.connected || voice.starting || voice.upgrading
  const empty = !live && !voice.review && (!decided || hiddenReceipt === decided.ticket) && !withdrawn && !results.length
  useEffect(() => {
    if (!empty) return
    history.replaceState(history.state, "", location.pathname)
    flowStore.setState({ resultOpen: false })
  }, [empty])
  useEffect(() => {
    if (!focus) return
    const element = document.getElementById(`result-${focus}`)
    element?.scrollIntoView({ block: "nearest" })
    element?.focus({ preventScroll: true })
    flowStore.setState({ resultFocus: null })
  }, [focus])
  return (
    <section aria-labelledby="flow-results-title" className="flex flex-col gap-3">
      <h1 id="flow-results-title" className="text-base font-semibold">
        {t("results")}
      </h1>
      <Withdrawn />
      <Expired />
      <Clarify />
      <BatchReview />
      <ReviewPanel withButtons />
      {decided && result && !voice.review && hiddenReceipt !== decided.ticket ? (
        <Receipt review={decided} outcome={result} />
      ) : null}
      <ResultsList rows={results} />
    </section>
  )
}
