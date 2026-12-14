"use client"

import * as React from "react"
import Link from "next/link"
import { usePathname, useRouter } from "next/navigation"
import { useLocale, useTranslations } from "next-intl"
import { ChevronRight, Globe, LogOut, Menu, Search } from "lucide-react"

import { useLogout, useSession } from "@sayla/api-client/auth"
import { useOrdersList } from "@sayla/api-client/endpoints/orders"
import { useSupplyLinksList } from "@sayla/api-client/endpoints/supply-links"
import {
  useUsersMe,
  useUsersWorkspaces,
} from "@sayla/api-client/endpoints/users"
import { sessionStore } from "@sayla/api-client/session"
import { LOCALE_COOKIE, locales } from "@sayla/i18n/locales"
import { Button, buttonVariants } from "@sayla/ui/components/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from "@sayla/ui/components/dropdown-menu"
import { Input } from "@sayla/ui/components/input"
import { SaylaLogo } from "@sayla/ui/components/logo"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@sayla/ui/components/select"
import { Sheet, SheetContent, SheetTitle } from "@sayla/ui/components/sheet"
import { AskFlow } from "@sayla/ui/components/ask-flow"
import { ThemeToggle } from "@sayla/ui/components/theme-toggle"
import { cn } from "@sayla/ui/lib/utils"

import { rightFor, useCan, useRights } from "@/lib/can"
import { useNavPrefs } from "@/lib/nav-prefs"
import { Sidebar } from "@/components/nav/sidebar"
import { currentItem, navTree } from "@/components/nav/nav-items"

/** Initials on the Sayla avatar (sidebar foot, phone bar). */
export function Avatar({ initials }: { initials?: string }) {
  return (
    <span
      aria-hidden="true"
      className="inline-flex size-9 shrink-0 items-center justify-center rounded-full bg-(--selection) text-[13px] font-semibold text-gold-ink"
    >
      {initials}
    </span>
  )
}

function NavList({
  onNavigate,
  mode = "desktop",
  footer,
}: {
  onNavigate?: () => void
  mode?: "desktop" | "phone"
  footer?: React.ReactNode
}) {
  const pathname = usePathname()
  const workspaceId = useSession((s) => s.workspaceId)
  // The menu counts, read from the lists' totals (no sums in the browser), and only those the
  // member may read: the API answers 403 to the rest.
  const on = (allowed: boolean) => ({
    query: { enabled: Boolean(workspaceId) && allowed },
  })
  const open = useOrdersList(
    workspaceId ?? "",
    { status: "open", page_size: 1 },
    on(useCan("order.list"))
  )
  const pending = useSupplyLinksList(
    workspaceId ?? "",
    { status: "pending", direction: "incoming", page_size: 1 },
    on(useCan("workspace_admin"))
  )
  const counts = {
    orders: open.data?.meta.total ?? 0,
    supply: pending.data?.meta.total ?? 0,
  }
  // Only the entries the member may use (all of them until /me answers, so nothing jumps for
  // most).
  const { read, may } = useRights()
  const canSee = (href: string) => {
    const right = rightFor(href)
    return !read || !right || may(right)
  }
  const prefs = useNavPrefs(pathname)
  return (
    <Sidebar
      tree={navTree}
      pathname={pathname}
      pins={prefs.pins}
      recents={prefs.recent}
      counts={counts}
      canSee={canSee}
      onPin={prefs.setPins}
      onNavigate={onNavigate}
      mode={mode}
      footer={footer}
    />
  )
}

function useWorkspaces() {
  const token = useSession((s) => s.token)
  return useUsersWorkspaces({ query: { enabled: Boolean(token) } })
}

function UserTile() {
  const t = useTranslations()
  const me = useUsersMe()
  const user = me.data?.data.user
  const workspaceId = useSession((s) => s.workspaceId)
  const workspace = useWorkspaces().data?.data.find((w) => w.id === workspaceId)
  const logout = useLogout()
  return (
    <div className="mt-auto flex items-center gap-2.5 border-t border-border p-2">
      <Avatar initials={user?.initials} />
      <div className="min-w-0 flex-1">
        {/* min-h: the lines keep their height while the name loads. */}
        <p className="min-h-[1lh] truncate text-[13px] font-semibold">
          {user?.name}
        </p>
        <p className="min-h-[1lh] truncate text-xs text-muted-foreground">
          {workspace?.display_name}
        </p>
      </div>
      {logout.isError?<span role="alert" className="text-xs">{t("common.error")}</span>:null}
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={t("common.logout")}
        disabled={logout.isPending}
        onClick={() => logout.mutate()}
      >
        <LogOut aria-hidden="true" />
      </Button>
    </div>
  )
}

function WorkspacePicker({ className }: { className?: string }) {
  const t = useTranslations()
  const workspaceId = useSession((s) => s.workspaceId)
  const list = useWorkspaces().data?.data ?? []
  const options = list.map((w) => ({ value: w.id, label: w.display_name }))
  return (
    <Select
      items={options}
      // Until the list loads there's no name to show: no value, so the raw id never flashes.
      value={options.length ? (workspaceId ?? null) : null}
      onValueChange={(v) => {
        if (v) sessionStore.getState().selectWorkspace(v)
      }}
    >
      <SelectTrigger aria-label={t("common.workspace")} className={className}>
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {options.map((o) => (
          <SelectItem key={o.value} value={o.value}>
            {o.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}

/** Language picker: the same cookie as @sayla/i18n's LocaleSwitcher, drawn as a menu. */
export function LocaleMenu({ withName = false }: { withName?: boolean }) {
  const t = useTranslations("common")
  const locale = useLocale()
  const router = useRouter()
  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={
          <Button
            variant="ghost"
            size={withName ? "sm" : "icon"}
            aria-label={t("language")}
          />
        }
      >
        {withName ? (
          <>
            <Globe aria-hidden="true" />
            {t(`languages.${locale}`)}
          </>
        ) : (
          locale.toUpperCase()
        )}
      </DropdownMenuTrigger>
      <DropdownMenuContent>
        <DropdownMenuRadioGroup
          value={locale}
          onValueChange={(value: string) => {
            document.cookie = `${LOCALE_COOKIE}=${value}; path=/; max-age=31536000; samesite=lax`
            router.refresh()
          }}
        >
          {locales.map((l) => (
            <DropdownMenuRadioItem key={l} value={l}>
              {t(`languages.${l}`)}
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

/** The quick search is the API's global search: offered while /me loads, then only with the right. */
function useSearchAllowed() {
  const { read, may } = useRights()
  return !read || may("workspace.global-search")
}

function TopBar() {
  const t = useTranslations()
  const search = useSearchAllowed()
  const router = useRouter()
  const pathname = usePathname()
  const workspaceId = useSession((s) => s.workspaceId)
  const workspace = useWorkspaces().data?.data.find((w) => w.id === workspaceId)
  const active = currentItem(navTree, pathname)
  return (
    <div
      data-topbar=""
      className="hidden min-h-[60px] items-center gap-3 border-b border-border py-2 md:flex"
    >
      {/* Drawn once the workspace name is known, so the page name never slides along. */}
      {/* Below xl the sidebar already marks the page, and the bar has no room for the crumb. */}
      <p className="flex min-w-0 flex-1 items-center gap-1.5 text-[13px] text-muted-foreground max-xl:hidden">
        {workspace ? (
          <>
            <span className="min-w-0 truncate">{workspace.display_name}</span>
            <ChevronRight
              aria-hidden="true"
              className="size-4 shrink-0"
              strokeWidth={1.75}
            />
            <b className="font-semibold whitespace-nowrap text-foreground">
              {active ? t(active.label) : null}
            </b>
          </>
        ) : null}
      </p>
      {/* Anchored right with a fixed width, so names loading on the left never move it. Kept in
          place but invisible (out of reach) for a member who may not search. */}
      <form
        role="search"
        className={cn(
          "relative w-[340px] shrink-0 max-xl:w-auto max-xl:min-w-0 max-xl:flex-1 min-[1400px]:w-[420px]",
          !search && "invisible"
        )}
        onSubmit={(e) => {
          e.preventDefault()
          const q = String(new FormData(e.currentTarget).get("q") ?? "")
          router.push(`/search?${new URLSearchParams(q ? { q } : {})}`)
        }}
      >
        <Search
          aria-hidden="true"
          strokeWidth={1.75}
          className="pointer-events-none absolute top-1/2 left-3.5 size-[18px] -translate-y-1/2 text-muted-foreground"
        />
        <Input
          name="q"
          type="search"
          aria-label={t("shell.search")}
          placeholder={t("shell.searchPlaceholder")}
          className="h-10 pl-10"
        />
      </form>
      <WorkspacePicker className="w-[200px] max-lg:w-[160px]" />
      <AskFlow app="office" path={pathname} workspace={workspaceId} label={t("common.askFlow")} hint={t("common.opensNewTab")} />
      <LocaleMenu />
      <ThemeToggle label={t("common.theme")} />
    </div>
  )
}

function MobileBar({ onMenu }: { onMenu: () => void }) {
  const t = useTranslations()
  const user = useUsersMe().data?.data.user
  const pathname=usePathname()
  const workspaceId=useSession(s=>s.workspaceId)
  const search = useSearchAllowed()
  return (
    <div className="flex min-h-[60px] items-center gap-2.5 border-b border-border py-2 md:hidden">
      <Button
        variant="ghost"
        size="icon"
        aria-label={t("shell.openMenu")}
        onClick={onMenu}
      >
        <Menu aria-hidden="true" />
      </Button>
      <SaylaLogo className="h-auto w-[112px]" />
      <span className="flex-1" />
      <AskFlow compact app="office" path={pathname} workspace={workspaceId} label={t("common.askFlow")} hint={t("common.opensNewTab")} />
      {search ? (
        <Link
          href="/search"
          aria-label={t("shell.search")}
          className={buttonVariants({ variant: "ghost", size: "icon" })}
        >
          <Search aria-hidden="true" />
        </Link>
      ) : null}
      <Avatar initials={user?.initials} />
    </div>
  )
}

/**
 * The signed-in frame (OfficeOverview): fixed sidebar and top bar on a desktop; on a phone a
 * slim bar whose menu button slides the same sidebar in as a sheet. Switched by CSS, so the
 * first paint is already right (no layout shift).
 */
export function AppShell({ children }: { children: React.ReactNode }) {
  const t = useTranslations()
  const [menu, setMenu] = React.useState(false)
  return (
    <div className="flex min-h-svh items-start max-md:flex-col max-md:items-stretch">
      <aside className="sticky top-0 hidden h-dvh w-[238px] shrink-0 flex-col border-r border-border bg-muted px-3.5 pt-6 pb-3 md:flex">
        <NavList footer={<UserTile />} />
      </aside>
      <div className="flex min-w-0 flex-1 flex-col gap-5 px-[22px] pb-5 max-md:gap-3 max-md:px-3">
        <MobileBar onMenu={() => setMenu(true)} />
        <TopBar />
        <main className="flex min-w-0 flex-col gap-5 max-md:gap-3">
          {children}
        </main>
      </div>
      <Sheet open={menu} onOpenChange={setMenu}>
        <SheetContent
          side="left"
          className={cn("w-[288px] px-3.5 py-[18px] md:hidden")}
        >
          <SheetTitle className="sr-only">{t("nav.label")}</SheetTitle>
          <NavList
            mode="phone"
            onNavigate={() => setMenu(false)}
            footer={
              <>
                <WorkspacePicker className="w-full" />
                <div className="flex items-center gap-2">
                  <LocaleMenu withName />
                  <ThemeToggle label={t("common.theme")} />
                </div>
                <UserTile />
              </>
            }
          />
        </SheetContent>
      </Sheet>
    </div>
  )
}
