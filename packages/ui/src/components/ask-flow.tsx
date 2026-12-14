"use client"

import { useSyncExternalStore } from "react"
import { MessageCircleQuestion, ArrowUpRight } from "lucide-react"
import { askFlowHref } from "@sayla/api-client/ask-flow"

const subscribe = () => () => {}
export function AskFlow({
  app,
  path,
  workspace,
  label,
  hint,
  compact = false,
}: {
  app: "office" | "field" | "till"
  path: string
  workspace?: string | null
  label: string
  hint: string
  compact?: boolean
}) {
  const origin = useSyncExternalStore(
    subscribe,
    () => window.location.origin,
    () => ""
  )
  const href = askFlowHref(app, origin, path, workspace)
  if (!href) return null
  return (
    <a
      href={href}
      target="_blank"
      rel="noopener noreferrer"
      title={label + " · " + hint}
      className="inline-flex min-h-11 min-w-11 shrink-0 items-center justify-center gap-1.5 rounded-lg px-2 text-sm font-medium hover:underline focus-visible:outline-2 focus-visible:outline-offset-2"
    >
      <MessageCircleQuestion className="size-5" aria-hidden="true" />
      <span className={compact ? "sr-only" : "whitespace-nowrap"}>{label}</span>
      <ArrowUpRight
        className={compact ? "size-3" : "size-4"}
        aria-hidden="true"
      />
      <span className="sr-only"> {hint}</span>
    </a>
  )
}
