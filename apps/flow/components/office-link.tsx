"use client"

import { useState, type ReactNode } from "react"
import { useTranslations } from "next-intl"
import { useVoice } from "@sayla/voice/components/provider"

/** The destination must come from an approved route, never free-form model text. */
export function OfficeLink({
  href,
  className,
  children,
}: {
  href: string
  className?: string
  children?: ReactNode
}) {
  const voice = useVoice()
  const t = useTranslations()
  const [stopping, setStopping] = useState(false)
  const [failed, setFailed] = useState(false)
  if (
    stopping ||
    failed ||
    (!voice.textOnly && (voice.connected || voice.starting || voice.upgrading))
  ) {
    return (
      <div>
        <button
          className={className}
          disabled={stopping}
          onClick={async () => {
            setStopping(true)
            try {
              await voice.end()
              window.location.assign(href)
            } catch {
              setFailed(true)
              setStopping(false)
            }
          }}
        >
          {children && <>{children} · </>}
          {t("flow.chat.stopAndOpen")}
        </button>
        {failed && <p role="alert">{t("common.error")}</p>}
      </div>
    )
  }
  return (
    <a
      className={className}
      href={href}
      target="_blank"
      rel="noopener noreferrer"
    >
      {children ?? t("flow.chat.openInOffice")} <span aria-hidden>↗</span>
    </a>
  )
}
