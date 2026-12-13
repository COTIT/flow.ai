"use client"

import { useTranslations } from "next-intl"

import { VoiceActivity } from "@verzo/voice/components/activity"
import { useVoice } from "@verzo/voice/components/provider"
import { sessionPhase } from "@verzo/voice/lib/presentation"
import { useFlow } from "@/lib/flow-store"

/** Short state words under the orb: never colour or motion alone. */
export function OrbCaption() {
  const t = useTranslations()
  const voice = useVoice()
  const endedByUser = useFlow((s) => s.endedByUser)
  const { phase } = sessionPhase({ ...voice, endedByUser })
  if (phase === "live")
    return (
      <div className="flex items-center gap-2">
        {!voice.textOnly && !voice.muted && !voice.busy && (
          <span className="sf-wave" aria-hidden>
            <i />
            <i />
            <i />
            <i />
            <i />
          </span>
        )}
        <VoiceActivity compact />
      </div>
    )
  return (
    <p className="text-sm text-muted-foreground" data-caption={phase}>
      {phase === "ended" ? t("shell.ended") : t("voice.welcome")}
    </p>
  )
}
