/**
 * Rules for the "Updating" bar (components/nav-progress.tsx). Pure, so they are unit tested;
 * the component only wires them to document events.
 */

type Click = Pick<
  MouseEvent,
  "button" | "metaKey" | "ctrlKey" | "shiftKey" | "altKey" | "defaultPrevented"
>
type Anchor = Pick<HTMLAnchorElement, "href" | "target" | "hasAttribute">

/** A new path or query on this origin; a hash alone or another site is not a page change. */
export function changesPage(to: URL, here: URL): boolean {
  return (
    to.origin === here.origin &&
    (to.pathname !== here.pathname || to.search !== here.search)
  )
}

/** Only a plain left click that leaves this page for another in-shop page in this tab. */
export function clickStarts(e: Click, a: Anchor, here: URL): boolean {
  if (e.button !== 0 || e.defaultPrevented) return false
  if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return false
  if ((a.target && a.target !== "_self") || a.hasAttribute("download"))
    return false
  return changesPage(new URL(a.href, here), here)
}

// Holds keep the bar busy while a stand-in screen (a loading skeleton or a saved page) is
// up, because the URL has already changed by then but the fresh page has not landed.
let holds = 0
const listeners = new Set<() => void>()
const emit = () => listeners.forEach((l) => l())

export const navHeld = () => holds > 0

export function subscribeNavHold(listener: () => void) {
  listeners.add(listener)
  return () => void listeners.delete(listener)
}

/** Returns the release; calling it twice is harmless. */
export function holdNavProgress(): () => void {
  holds++
  emit()
  let held = true
  return () => {
    if (!held) return
    held = false
    holds--
    emit()
  }
}
