"use client"

import Link from "next/link"
import { usePathname } from "next/navigation"
import { useTranslations } from "next-intl"
import { useIsMutating, useQueryClient } from "@tanstack/react-query"

import { useTillLogout } from "@sayla/api-client/endpoints/till"
import { Button } from "@sayla/ui/components/button"
import { Notice } from "@sayla/ui/components/notice"
import { SaylaLogo } from "@sayla/ui/components/logo"
import { QueueRunner } from "@/components/queue-runner"
import { AskFlow } from "@sayla/ui/components/ask-flow"
import { ThemeToggle } from "@sayla/ui/components/theme-toggle"
import { tillStore, useTill } from "@/lib/till-store"

const nav = [
  { href: "/sale", label: "nav.sale" },
  { href: "/drawer", label: "nav.drawer" },
  // Phones reach it from the Drawer screen: three tabs don't fit beside Lock at 375 px.
  { href: "/returns", label: "nav.returns", phone: false },
] as const

const switchKey = ["switch-cashier"]

/** Staff handoff must revoke the browser family before another cashier can start. */
export function useLock() {
  const device = useTill((s) => s.device)
  const session = useTill((s) => s.session)
  const queryClient = useQueryClient()
  const pending = useIsMutating({ mutationKey: switchKey }) > 0
  const logout = useTillLogout({
    mutation: {
      mutationKey: switchKey,
      networkMode: "always",
      retry: false,
      onSettled: (_, error) => {
        if (error && session?.staff_session) return
        if (tillStore.getState().session?.token === session?.token)
          tillStore.getState().signOut()
      },
    },
    request: { timeout: 10000 },
  })
  return {
    pending,
    failed: logout.isError,
    lock: () => {
      if (
        !device ||
        !session ||
        queryClient.isMutating({ mutationKey: switchKey })
      )
        return
      // The catalog sync runs with the cashier's session: stop it before that session ends.
      void queryClient.cancelQueries({ queryKey: ["till-catalog"] })
      logout.mutate({ workspace: device.workspaceId })
    },
  }
}

/** The signed-in top bar (TillSale): logo, Sale/Drawer, status, register · user, theme, Lock. */
export function TillTop() {
  const t = useTranslations()
  const pathname = usePathname()
  const workspace=useTill(s=>s.device?.workspaceId)
  const session = useTill((s) => s.session)
  const { lock, pending, failed } = useLock()
  return (
    <>
      <header className="till-top">
        <SaylaLogo className="h-7 w-[108px]" />
        <nav aria-label={t("nav.label")} className="flex gap-1">
          {nav.map((item) => (
            <Link
              key={item.href}
              href={item.href}
              // No prefetch: a till runs on flaky networks and has few screens.
              prefetch={false}
              aria-current={pathname.startsWith(item.href) ? "page" : undefined}
              className={"phone" in item ? "till-tab no-phone" : "till-tab"}
            >
              {t(item.label)}
            </Link>
          ))}
        </nav>
        <span className="grow" />
        <AskFlow compact app="till" path={pathname} workspace={workspace} label={t("common.askFlow")} hint={t("common.opensNewTab")} />
        <QueueRunner />
        <span className="who no-phone">
          {session?.register.name} · {session?.user.name}
        </span>
        <ThemeToggle label={t("common.theme")} className="size-11" />
        <Button
          variant="outline"
          className="btn-44"
          disabled={pending}
          onClick={lock}
        >
          {t("nav.lock")}
        </Button>
      </header>
      {failed && <Notice variant="error" title={t("nav.switchFailed")} />}
    </>
  )
}
