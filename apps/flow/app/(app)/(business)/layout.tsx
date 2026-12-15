"use client"

import "../../../../office/app/business-tables.css"
import { usePathname } from "next/navigation"
import { useSession } from "@sayla/api-client/auth"
import { rightFor, useRights } from "../../../../office/lib/can"
import { NoAccess } from "../../../../office/components/states"

export default function BusinessLayout({
  children,
}: {
  children: React.ReactNode
}) {
  const workspace = useSession((s) => s.workspaceId)
  const right = rightFor(usePathname())
  const rights = useRights()
  if (!workspace || !rights.read) return null
  if (right && !rights.may(right)) return <NoAccess />
  return (
    <section key={workspace} className="sf-business flex min-w-0 flex-col gap-4">
      {children}
    </section>
  )
}
