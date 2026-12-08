"use client"

import type { ReactNode } from "react"
import Link from "next/link"
import { ArrowLeft } from "lucide-react"
import { useTranslations } from "next-intl"

/**
 * Frame for a group workflow screen in Flow (WF-01..WF-22). The screens themselves are shared with
 * Office (`@verzo/ui/components/integrations/*`); Flow adds only this frame around them: one tap back
 * to all workflows and, when given, the sentence to say for the screen's main action.
 */
export function WorkflowPage({
  title,
  intro,
  say,
  children,
}: {
  title: string
  intro: string
  say?: string
  children: ReactNode
}) {
  const t = useTranslations("workflowFrame")
  return (
    <section className="mx-auto flex w-full max-w-5xl min-w-0 flex-col gap-5 p-1 pb-8">
      <div className="flex flex-col gap-1">
        <Link
          href="/workflows"
          // No prefetch: the hub is its own route; a link shown on every screen need not preload it.
          prefetch={false}
          className="-ml-2 inline-flex min-h-11 w-fit items-center gap-1 rounded-md px-2 text-sm text-muted-foreground hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
        >
          <ArrowLeft aria-hidden className="size-4" />
          {t("back")}
        </Link>
        <h1 className="text-2xl font-semibold tracking-tight text-balance">
          {title}
        </h1>
        <p className="text-sm text-muted-foreground">{intro}</p>
        {say ? (
          <p
            data-testid="workflow-say"
            className="text-sm text-muted-foreground"
          >
            {t("say", { phrase: say })}
          </p>
        ) : null}
      </div>
      {children}
    </section>
  )
}
