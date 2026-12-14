"use client"
import { useLinkStatus } from "next/link"

export function PendingLink() {
  const { pending } = useLinkStatus()
  return pending ? <span aria-hidden data-nav-pending hidden /> : null
}
