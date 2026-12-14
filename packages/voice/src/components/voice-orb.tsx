"use client"

import { useVoice } from "./provider"
import { SaylaOrb, type SaylaOrbProps } from "./sayla-orb"
import { orbState, type OrbState } from "../lib/orb"

/** The Sayla orb wired to the voice session: state from the session, level from the right voice. */
export function VoiceOrb({
  label,
  ...props
}: Omit<SaylaOrbProps, "state" | "level" | "label"> & {
  label: (state: OrbState) => string
}) {
  const voice = useVoice()
  const state = orbState(voice)
  // Listening follows the user's microphone, speaking follows Sayla's voice.
  const level =
    state === "speaking"
      ? voice.outputLevel
      : state === "listening"
        ? voice.inputLevel
        : undefined
  return (
    <SaylaOrb {...props} state={state} level={level} label={label(state)} />
  )
}
