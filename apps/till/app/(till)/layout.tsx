"use client"

import * as React from "react"
import { usePathname, useRouter } from "next/navigation"
import { useTranslations } from "next-intl"

import { tillMe } from "@sayla/api-client/endpoints/till"
import { Notice } from "@sayla/ui/components/notice"
import { TillTop } from "@/components/till-top"
import { tillStore, useTill } from "@/lib/till-store"
import { useOnline } from "@/lib/use-online"

/** Logged-in frame for the till screens: guard, top bar, offline warning. */
export default function TillLayout({
  children,
}: {
  children: React.ReactNode
}) {
  const t = useTranslations()
  const router = useRouter()
  const pathname = usePathname()
  const hydrated = useTill((s) => s.hydrated)
  const device = useTill((s) => s.device)
  const session = useTill((s) => s.session)
  const manualLogin = useTill((s) => s.manualLogin)
  const online = useOnline()
  React.useEffect(() => {
    if (!hydrated) return
    if (!device) router.replace("/setup")
    else if (!session) {
      // A switch starts a fresh sale. A deep link can resume its intended screen.
      router.replace(
        manualLogin || pathname === "/sale"
          ? "/login"
          : `/login?next=${encodeURIComponent(pathname)}`
      )
    }
  }, [hydrated, device, session, router, manualLogin, pathname])

  // The stored login may predate a field (currency, accepted cash) or a settings change:
  // refresh the register from /till/me on start and whenever the till comes back online.
  const token = session?.token
  const staffExpiry = session?.staff_session ? session.expires_at : undefined
  React.useEffect(() => {
    if (!staffExpiry) return
    const timer = window.setTimeout(
      () => {
        if (tillStore.getState().session?.token === token)
          tillStore.getState().signOut("expired")
      },
      Math.max(0, Date.parse(staffExpiry) - Date.now())
    )
    return () => window.clearTimeout(timer)
  }, [staffExpiry, token])
  React.useEffect(() => {
    if (!token || !device) return
    const refresh = () =>
      tillMe(device.workspaceId)
        .then(({ data }) => {
          const now = tillStore.getState().session
          if (now?.token === token)
            tillStore.getState().signIn({ ...now, ...data })
        })
        .catch(() => undefined) // offline or ended: the stored copy stands, a 401 logs out
    void refresh()
    window.addEventListener("online", refresh)
    if (staffExpiry) {
      window.addEventListener("focus", refresh)
      window.addEventListener("pageshow", refresh)
    }
    return () => {
      window.removeEventListener("online", refresh)
      window.removeEventListener("focus", refresh)
      window.removeEventListener("pageshow", refresh)
    }
  }, [token, device, staffExpiry])

  if (!hydrated || !device || !session)
    return <main className="till" aria-busy aria-label={t("common.loading")} />

  return (
    <div className="till">
      <TillTop />
      {/* The queue shows its own warning, with Sync now. */}
      {online || pathname.startsWith("/queue") ? null : (
        <Notice
          variant="warning"
          className="mx-3 mt-3 print:hidden"
          title={t("offline.title")}
        >
          {t("offline.body")}
        </Notice>
      )}
      {children}
    </div>
  )
}
