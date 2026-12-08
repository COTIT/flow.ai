"use client"

import * as React from "react"
import { usePathname, useSearchParams } from "next/navigation"
import { useTranslations } from "next-intl"

import {
  changesPage,
  clickStarts,
  holdNavProgress,
  navHeld,
  subscribeNavHold,
} from "@/lib/nav-progress"

// Never stuck: a navigation that never lands (a failed fetch, a same-URL refresh) lets go here.
const SAFETY_MS = 10_000
const noop = () => () => {}

// A route whose loading screen was not prefetched commits its URL with nothing in <main>
// yet; that gap counts as busy too. `main` is the root layout's, so it is always there.
const mainEmpty = () => document.querySelector("main")?.childElementCount === 0
function watchMain(onChange: () => void) {
  const main = document.querySelector("main")
  if (!main) return () => {}
  const observer = new MutationObserver(onChange)
  observer.observe(main, { childList: true })
  return () => observer.disconnect()
}

/**
 * A 2 px "Updating" bar fixed at the top of the viewport. Busy from a full page load until
 * hydration, and from an in-shop link click, GET form submit or back/forward until the new
 * URL commits with content in <main> (or a `NavHold` lets go). Fixed and out of flow, so it never moves content.
 */
export function NavProgress() {
  // useSearchParams needs a boundary; a statically rendered page shows the busy bar until hydration.
  return (
    <React.Suspense fallback={<Bar busy />}>
      <Watcher />
    </React.Suspense>
  )
}

/** Keeps the bar busy while mounted: for a stand-in screen shown before the fresh page lands. */
export function NavHold() {
  React.useLayoutEffect(() => holdNavProgress(), [])
  return null
}

function Watcher() {
  const key = `${usePathname()}?${useSearchParams()}`
  const hydrated = React.useSyncExternalStore(
    noop,
    () => true,
    () => false
  )
  const held = React.useSyncExternalStore(
    subscribeNavHold,
    navHeld,
    () => false
  )
  const empty = React.useSyncExternalStore(watchMain, mainEmpty, () => false)
  const [started, setStarted] = React.useState<string | null>(null)
  const [seen, setSeen] = React.useState(key)
  if (seen !== key) {
    // The new URL committed: the navigation that started from the old one is done.
    setSeen(key)
    setStarted(null)
  }
  const keyRef = React.useRef(key)
  const hrefRef = React.useRef("")

  React.useEffect(() => {
    keyRef.current = key
    hrefRef.current = location.href
  }, [key])

  React.useEffect(() => {
    const start = () => setStarted(keyRef.current)
    const onClick = (e: MouseEvent) => {
      const a = e.target instanceof Element ? e.target.closest("a") : null
      if (a && clickStarts(e, a, new URL(location.href))) start()
    }
    const onSubmit = (e: SubmitEvent) => {
      const form = e.target
      if (!(form instanceof HTMLFormElement) || e.defaultPrevented) return
      if (form.method !== "get" || (form.target && form.target !== "_self"))
        return
      const to = new URL(form.action)
      // shortcut: ignores a submitter's formaction/formmethod; none of the shop's GET forms use them.
      const data = new FormData(form, e.submitter)
      to.search = new URLSearchParams(
        data as unknown as Record<string, string>
      ).toString()
      if (changesPage(to, new URL(location.href))) start()
    }
    const onPop = () => {
      if (changesPage(new URL(location.href), new URL(hrefRef.current))) start()
    }
    // Capture, before next/link's own handler (also on document) prevents the default to route itself.
    window.addEventListener("click", onClick, true)
    document.addEventListener("submit", onSubmit)
    window.addEventListener("popstate", onPop)
    return () => {
      window.removeEventListener("click", onClick, true)
      document.removeEventListener("submit", onSubmit)
      window.removeEventListener("popstate", onPop)
    }
  }, [])

  React.useEffect(() => {
    if (started === null) return
    const timer = setTimeout(() => setStarted(null), SAFETY_MS)
    return () => clearTimeout(timer)
  }, [started])

  return <Bar busy={!hydrated || held || empty || started === key} />
}

function Bar({ busy }: { busy: boolean }) {
  const t = useTranslations("nav")
  return (
    <div
      role="progressbar"
      aria-label={t("updating")}
      data-testid="nav-progress"
      hidden={!busy}
      // The fade covers a page without JavaScript, whose server-rendered bar never hydrates.
      className="pointer-events-none fixed inset-x-0 top-0 z-50 h-0.5 animate-[nav-progress-gone_0s_10s_forwards] overflow-hidden"
    >
      <div className="h-full w-1/3 animate-[nav-progress-glide_1.2s_ease-in-out_infinite] bg-primary motion-reduce:w-full motion-reduce:animate-none" />
    </div>
  )
}
