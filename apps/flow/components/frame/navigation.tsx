"use client"
import Link from "next/link"
import { PendingLink } from "./pending-link"
import { Freshness } from "../registry/data-state"
import { TTL } from "@/lib/scene-data"
import { usePathname, useRouter } from "next/navigation"
import { useEffect, useRef, useState } from "react"
import { useTranslations } from "next-intl"
import {
  VolumeX,
  AudioLines,
  BriefcaseBusiness,
  House,
  Workflow,
  LayoutDashboard,
  Compass,
  History,
  Glasses,
  Store,
  FileSpreadsheet,
  Settings2,
  Check,
  ArrowRight,
  Bell,
  PanelLeft,
  X,
  LogOut,
} from "lucide-react"
import { useLogout } from "@sayla/api-client/auth"
import { useVoice } from "@sayla/voice/components/provider"
import { LocaleSwitcher } from "@sayla/i18n/locale-switcher"
import { ThemeToggle } from "@sayla/ui/components/theme-toggle"
import { Button } from "@sayla/ui/components/button"
import { Series } from "@sayla/voice/components/results/series"
import { flowStore, useFlow } from "@/lib/flow-store"
import { usePreference, Wordmark } from "./preferences"

import { useNotices } from "../home/noticed"
import { Recent } from "@/app/(app)/history/history"

type NavigationProps = {
  picker: React.ReactNode
  user?: string
  workspace?: string
  phase?: string
  onLogout: () => void
  disabled: boolean
  children: React.ReactNode
}

export function Navigation(props: NavigationProps) {
  const voice = useVoice()
  const notices = useNotices()
  return <NavigationFrame {...props} voice={voice} notices={notices} />
}

/** Only show destinations and the server-confirmed workspace while identity is pending. */
export function PendingNavigation({
  workspace,
  children,
}: Pick<NavigationProps, "workspace" | "children">) {
  const logout = useLogout()
  return (
    <NavigationFrame
      workspace={workspace}
      picker={null}
      onLogout={() => logout.mutate()}
      disabled={logout.isPending}
    >
      {children}
    </NavigationFrame>
  )
}

function NavigationFrame({
  picker,
  user,
  workspace,
  phase,
  onLogout,
  disabled,
  children,
  voice,
  notices,
}: NavigationProps & {
  voice?: ReturnType<typeof useVoice>
  notices?: ReturnType<typeof useNotices>
}) {
  const t = useTranslations()
  const path = usePathname()
  const router = useRouter()
  const voiceCall = voice?.connected && !voice.textOnly
  const home = usePreference("start")
  const bar = usePreference("bar")
  const [collapsed, collapse] = useState(false)
  const [choice, choose] = useState("/")
  const settings = useRef<HTMLDialogElement>(null)

  const drawer = useRef<HTMLDialogElement>(null)
  const initial = useRef(true)
  const result = useFlow((s) => s.resultOpen)
  const immersive = useFlow((s) => s.immersive)
  const { groups = [], alert, query } = notices ?? {}
  const nav = [
    { href: "/", label: t("design.voice"), icon: AudioLines },
    { href: "/dashboard", label: t("design.dashboard"), icon: LayoutDashboard },
    { href: "/explore", label: t("design.explore"), icon: Compass },
    ...(voice?.historyEnabled
      ? [{ href: "/history", label: t("history.title"), icon: History }]
      : []),
    { href: "/business", label: t("navx.business"), icon: BriefcaseBusiness },
    { href: "/workflows", label: t("flowWorkflows.nav"), icon: Workflow },
    { href: "/glass", label: "Sayla Glass", icon: Glasses },
    { href: "/storefront", label: t("flow.chat.storefront"), icon: Store },
    {
      href: "/imports/products",
      label: t("productBulk.title"),
      icon: FileSpreadsheet,
    },
  ]
  const active = nav.find((v) => v.href === path)
  useEffect(() => {
    if (!voice || !home.key || !initial.current) return
    initial.current = false
    if (
      path !== "/" ||
      location.search ||
      location.hash ||
      result ||
      voice.review ||
      voice.connected ||
      voice.starting
    )
      return
    if (home.value === "/dashboard") router.replace("/dashboard")
    else if (home.value !== "/") settings.current?.showModal()
  }, [home.key, home.value, path, result, voice, router])
  useEffect(() => {
    drawer.current?.close()
  }, [path])
  function visit(href: string) {
    if (href === "/")
      flowStore.setState({ immersive: false, resultOpen: false })
  }
  // An interrupted Home prefetch can cache a rejected chunk until after reconnect.
  // From scenes, let the queued navigation request Home once online.
  const homePrefetch = path.startsWith("/scenes/") ? false : undefined
  function prefetch(href: string) {
    if (href === "/") return homePrefetch ?? true
    // Dashboard shares chunks with scenes, even when no scene link prefetches.
    if (href === "/dashboard") return path !== "/"
    return ["/explore", "/glass", "/workflows"].includes(href) ? true : null
  }
  function navLink({ href, label, icon: I }: (typeof nav)[number]) {
    return (
      <Link
        key={href}
        href={href}
        prefetch={prefetch(href)}
        aria-current={path === href ? "page" : undefined}
        onNavigate={() => {
          drawer.current?.close()
          visit(href)
        }}
      >
        <PendingLink />
        <I />
        {label}
      </Link>
    )
  }
  const links = nav.map(navLink)
  const sidebar = (
    <>
      <Link
        href="/"
        prefetch={homePrefetch}
        aria-label="Sayla"
        onNavigate={() => {
          drawer.current?.close()
          visit("/")
        }}
      >
        <Wordmark />
      </Link>
      <div className="sf-company">
        <b>{workspace?.slice(0, 2).toUpperCase()}</b>
        <div>
          <strong>{workspace}</strong>
          <small>{t("common.workspace")}</small>
        </div>
      </div>
      <nav>{links}</nav>
      {voice?.historyEnabled && (
        <Recent onNavigate={() => drawer.current?.close()} />
      )}
      <div className="sf-settings">
        {voice?.historyEnabled && (
          <button
            aria-pressed={voice.privateAudio}
            onClick={() => voice.setPrivateAudio(!voice.privateAudio)}
          >
            <VolumeX aria-hidden />
            {t("shell.muteReplies")}
            {voice.privateAudio && <Check aria-hidden />}
          </button>
        )}
        {voice && (
          <button
            onClick={() => {
              drawer.current?.close()
              choose(home.value === "/dashboard" ? "/dashboard" : "/")
              settings.current?.showModal()
            }}
          >
            <Settings2 />
            {t("design.opening")}
          </button>
        )}
        <div className="flex items-center gap-1">
          <LocaleSwitcher />
          <ThemeToggle label={t("common.theme")} />
          <Button
            className="min-h-11 min-w-11"
            title={t("common.logout")}
            aria-label={t("common.logout")}
            variant="ghost"
            size="icon"
            disabled={disabled}
            onClick={() => {
              drawer.current?.close()
              onLogout()
            }}
          >
            <LogOut />
          </Button>
        </div>
        <div className="sf-company">
          <b>{user?.slice(0, 1)}</b>
          <strong>{user}</strong>
        </div>
      </div>
    </>
  )
  return (
    <div
      className="sf-layout"
      data-scene={path.startsWith("/scenes/") || undefined}
      data-collapsed={collapsed}
    >
      <aside data-flow-pane="navigation" className="sf-side">
        {sidebar}
      </aside>
      <dialog className="sf-drawer" ref={drawer} aria-label={t("shell.menu")}>
        <button
          aria-label={t("shell.hideHeader")}
          onClick={() => drawer.current?.close()}
        >
          <X />
        </button>
        <div data-flow-pane="navigation" className="sf-side">
          {sidebar}
        </div>
      </dialog>
      <div className="sf-body">
        <header
          id="flow-header"
          data-flow-header
          data-shown="true"
          className="sf-top"
        >
          <button
            data-flow-handle
            title={t("shell.menu")}
            aria-label={t("shell.menu")}
            onClick={() => {
              if (
                matchMedia("(max-width: 960px)").matches ||
                (path.startsWith("/scenes/") &&
                  matchMedia("(max-width: 1440px)").matches)
              ) {
                drawer.current?.showModal()
              } else collapse(!collapsed)
            }}
          >
            <PanelLeft />
          </button>
          {path === "/" && immersive && !result && phase === "live" ? (
            <button type="button" aria-label={t("shell.backHome")} title={t("shell.backHome")} onClick={() => {
              visit("/")
              requestAnimationFrame(() => document.querySelector<HTMLElement>("[data-home-orb]")?.focus())
            }}>
              <House />
            </button>
          ) : path !== "/" && (voice?.connected || voice?.starting) ? (
            <Link
              href="/"
              prefetch={homePrefetch}
              aria-label={t("shell.backHome")}
              onNavigate={() => visit("/")}
            >
              <House />
            </Link>
          ) : (
            <strong>{active?.label ?? t("flow.name")}</strong>
          )}
          {picker}
          {voice && !path.startsWith("/scenes/") && (path !== "/" || result || voice.connected || voice.starting) && (
            <div className="sf-refresh">
              <Freshness staleAfter={TTL.series} />
            </div>
          )}
          {phase && (
            <div className="ml-auto min-w-0 truncate text-xs text-muted-foreground" data-phase={phase}>
              <span className={phase === "ready" || phase === "ended" || voiceCall ? "sr-only" : "max-[960px]:sr-only"}>
                {t("shell.phase." + phase)}
              </span>
            </div>
          )}
          {query && (
            <Link
              href="/scenes/noticed"
              prefetch={false}
              onNavigate={() => void query.refetch({ cancelRefetch: false })}
              aria-label={
                query.isSuccess
                  ? t("scenes.noticed.headline", { count: groups.length })
                  : t("design.attention")
              }
            >
              <PendingLink />
              <Bell />
              {query.isError ? (
                <b>!</b>
              ) : (
                groups.length > 0 && <b>{groups.length}</b>
              )}
            </Link>
          )}
          {voice && path === "/" && !immersive && !result && (
            <div className="sf-switch">
              {["orb", "bar"].map((v) => (
                <button
                  key={v}
                  aria-pressed={(bar.value === "bar" ? "bar" : "orb") === v}
                  onClick={() => bar.save(v)}
                >
                  {t("design." + v)}
                </button>
              ))}
            </div>
          )}
        </header>
        {alert && (
          <Link className="sf-alert" role="status" href="/scenes/noticed" prefetch={false}>
            <Bell />
            {alert}
          </Link>
        )}
        {children}
        <nav
          className="sf-tabs"
          hidden={voice?.connected || voice?.starting}
          // The tabs reappear beneath End outside the frame's double-click guard.
          onClickCapture={(event) => {
            if (event.detail > 1) {
              event.preventDefault()
              event.stopPropagation()
            }
          }}
        >
          {links.slice(0, voice?.historyEnabled ? 4 : 3)}
        </nav>
      </div>
      <dialog
        ref={settings}
        className="sf-welcome"
        data-flow-pane="opening-settings"
        aria-labelledby="opening-title"
      >
        <Wordmark />
        <h1 id="opening-title">{t("design.start")}</h1>
        <p>{t("design.change")}</p>
        <div>
          {nav.slice(0, 2).map(({ href, label }, i) => (
            <button
              key={href}
              aria-pressed={choice === href}
              onClick={() => choose(href)}
            >
              <span className="sf-mini">
                {i ? (
                  <>
                    <Series line values={[4, 8, 6, 9, 8, 12]} />
                    <Series line={false} values={[6, 3, 8, 4, 9]} />
                  </>
                ) : (
                  <span className="sf-ball" />
                )}
              </span>
              <strong>
                {label} {choice === href && <Check />}
              </strong>
              <small>
                {t(i ? "design.dashboardText" : "design.voiceText")}
              </small>
            </button>
          ))}
        </div>
        <Button
          className="min-h-11"
          onClick={() => {
            home.save(choice)
            settings.current?.close()
            visit(choice)
            router.push(choice)
          }}
        >
          {t("design.continue")}
          <ArrowRight />
        </Button>
      </dialog>
    </div>
  )
}
