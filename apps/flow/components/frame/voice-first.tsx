"use client"

import { ChevronDown, SlidersHorizontal } from "lucide-react"
import { useTranslations } from "next-intl"
import { CallTip } from "@sayla/voice/components/controls"
import { useVoice } from "@sayla/voice/components/provider"

export function MicMode() {
  const t = useTranslations()
  const voice = useVoice()
  return (
    <label className="relative grid size-11 place-items-center rounded-full inset-ring inset-ring-input text-foreground focus-within:ring-2 focus-within:ring-ring hover:bg-accent">
      <ChevronDown aria-hidden className="size-4 max-[640px]:hidden" />
      <SlidersHorizontal aria-hidden className="hidden size-5 max-[640px]:block" />
      <CallTip>
        <select
          className="absolute inset-0 size-full cursor-pointer opacity-0"
          aria-label={t("shell.mic")}
          value={voice.micMode}
          onChange={(event) =>
            voice.setMicMode(event.target.value === "hold" ? "hold" : "open")
          }
        >
          <option value="open">{t("shell.handsFree")}</option>
          <option value="hold">{t("shell.holdMode")}</option>
        </select>
      </CallTip>
    </label>
  )
}

export function VoiceWaves() {
  return (
    <div className="sf-voice-waves" aria-hidden>
      {[0, 1].map((side) => (
        <span key={side}>
          {Array.from({ length: 32 }, (_, i) => (
            <i
              key={i}
              style={{
                height:
                  5 +
                  i * (1.4 + Math.sin(i * 0.76) + 0.48 * Math.cos(i * 2)) +
                  "%",
              }}
            />
          ))}
        </span>
      ))}
    </div>
  )
}
