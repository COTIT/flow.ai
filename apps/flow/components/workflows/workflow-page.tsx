"use client"

import type { ReactNode } from "react"

/**
 * Frame for a group workflow screen in Flow (WF-01..WF-22). The screens themselves are shared with
 * Office (`@verzo/ui/components/integrations/*`); Flow adds only this frame around them.
 */
export function WorkflowPage({
  title,
  intro,
  children,
}: {
  title: string
  intro: string
  children: ReactNode
}) {
  return (
    <section className="mx-auto flex w-full max-w-5xl min-w-0 flex-col gap-5 p-1 pb-8">
      <div className="flex flex-col gap-1">
        <h1 className="text-2xl font-semibold tracking-tight text-balance">
          {title}
        </h1>
        <p className="text-sm text-muted-foreground">{intro}</p>
      </div>
      {children}
    </section>
  )
}
