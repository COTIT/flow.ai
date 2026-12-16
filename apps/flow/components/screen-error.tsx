"use client"

import { useEffect, useSyncExternalStore } from "react"
import Link from "next/link"
import { useTranslations } from "next-intl"

import { Button } from "@sayla/ui/components/button"
import { Notice } from "@sayla/ui/components/notice"
import { isLoadFailure, RETRY_FAILED_SCREEN } from "@/lib/load-failure"

const watchOnline = (changed: () => void) => {
  addEventListener("online", changed)
  addEventListener("offline", changed)
  return () => {
    removeEventListener("online", changed)
    removeEventListener("offline", changed)
  }
}

const reload = () => location.reload()

/** Scenes retry their own import. Other routes need a reload to clear Next's failed import. */
export function ScreenError({ error, reset, retryLoad = reload }: {
  error: Error
  reset: () => void
  retryLoad?: () => void
}) {
  const t = useTranslations("flow")
  const load = isLoadFailure(error)
  const online = useSyncExternalStore(watchOnline, () => navigator.onLine, () => true)

  // Back online: load the page once by itself.
  useEffect(() => {
    if (!load) return
    addEventListener(RETRY_FAILED_SCREEN, retryLoad, { once: true })
    return () => removeEventListener(RETRY_FAILED_SCREEN, retryLoad)
  }, [load, retryLoad])

  return (
    <Notice
      variant="error"
      title={load ? t("loadFailed") : t("crashed")}
      action={
        <div className="flex flex-wrap items-center gap-3">
          <Button
            variant="outline"
            size="sm"
            onClick={() => (load ? navigator.onLine && retryLoad() : reset())}
          >
            {t("retry")}
          </Button>
          <Link className="text-sm font-medium underline-offset-4 hover:underline" href="/">
            {t("goHome")}
          </Link>
        </div>
      }
    >
      {load ? (online ? t("loadFailedText") : t("loadFailedOffline")) : t("crashedText")}
    </Notice>
  )
}
