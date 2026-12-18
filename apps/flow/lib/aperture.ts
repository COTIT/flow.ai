import { orbState, type OrbVoice } from "@sayla/voice/lib/orb"
import type { VoiceOutcome } from "@sayla/voice/lib/client-contract"

export const RESULT_MS = 1500
export type ApertureState =
  "idle" | "listening" | "thinking" | "speaking" | "success" | "error"

// Aperture radius, rotation rate, scallop depth, error split and Sayla gradient.
export const looks = {
  idle: [56, 0.34, 3, 0, "#bdeb94", "#f1d777", "#9280e8"],
  listening: [68, 0.54, 3, 0, "#bdeb94", "#e2d7fc", "#9280e8"],
  thinking: [47, 1.28, 8, 0, "#ffee9f", "#f1d777", "#b88527"],
  speaking: [52, 0.79, 5, 0, "#e2d7fc", "#9280e8", "#7058af"],
  success: [72, 0.38, 3, 0, "#f6ffdf", "#bdeb94", "#609a61"],
  error: [45, 0.21, 3, 5, "#fff0ed", "#ffb9ae", "#a4302a"],
} as const

// A completed conversation turn isn't a receipt. Unknown, partial and expired reviews
// retain their own status in the task UI. Never paint them as a confirmed result.
export function apertureResult(
  voice: Pick<OrbVoice, "error" | "expired"> & { outcome: VoiceOutcome | null }
) {
  const { outcome, error, expired } = voice
  if (outcome?.status === "failed")
    return { event: outcome, state: "error" as const }
  if (error && !expired && !outcome)
    return { event: error, state: "error" as const }
  if (outcome?.status === "completed")
    return { event: outcome, state: "success" as const }
  return null
}

export function apertureActivity(voice: OrbVoice) {
  // A lingering error message must not pin the ring to red after its brief cue.
  const state = orbState({ ...voice, error: "" })
  if (voice.connected && voice.speaking) return "speaking"
  return state
}

export function apertureLook(
  state: ReturnType<typeof orbState> | "success"
): ApertureState {
  switch (state) {
    case "connecting":
    case "recovering":
    case "executing":
    case "thinking":
      return "thinking"
    case "ended":
    case "waiting":
      return "idle"
    default:
      return state
  }
}

export function speechLevel(
  voice: Pick<
    OrbVoice,
    "connected" | "textOnly" | "speaking" | "muted" | "capturePaused"
  > & {
    inputLevel: () => number
    outputLevel: () => number
  }
) {
  if (!voice.connected || voice.textOnly) return 0
  const level = voice.speaking
    ? voice.outputLevel()
    : voice.muted || voice.capturePaused
      ? 0
      : voice.inputLevel()
  // Ignore microphone noise. A negative level contracts the iris for playback.
  const gain = Number.isFinite(level)
    ? Math.min(1, Math.max(0, level - 0.025) * 2.6)
    : 0
  return voice.speaking && gain ? -gain : gain
}

export const quality = [
  { pixels: 128, strands: 72, fps: 20 },
  { pixels: 192, strands: 112, fps: 30 },
  { pixels: 288, strands: 168, fps: 60 },
] as const

// Measure the browser's frame cadence, including frames skipped by our own cap.
// A short main-thread stall shouldn't change detail. Recover more slowly than we step down.
export function adaptiveQuality() {
  let tier = quality.length - 1
  let slow = 0
  let stable = 0
  return (ms: number) => {
    const budget = 1000 / quality[tier]!.fps
    slow = ms > budget * 1.4 ? slow + 1 : Math.max(0, slow - 1)
    stable =
      tier < quality.length - 1 && ms < 1150 / quality[tier + 1]!.fps
        ? stable + ms
        : 0
    if (slow >= 12 && tier > 0) {
      tier--
      slow = stable = 0
    } else if (stable > 6000) {
      tier++
      slow = stable = 0
    }
    return quality[tier]!
  }
}
