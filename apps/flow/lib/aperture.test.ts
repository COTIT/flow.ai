import { describe, expect, it, vi } from "vitest"
import {
  adaptiveQuality,
  apertureActivity,
  apertureLook,
  apertureResult,
  quality,
  speechLevel,
} from "./aperture"

describe("Aperture", () => {
  const voice = {
    connected: true,
    starting: false,
    upgrading: false,
    busy: false,
    thinking: false,
    requesting: false,
    textOnly: false,
    muted: false,
    capturePaused: false,
    speaking: false,
    error: "",
    unfinished: null,
    review: null,
    messages: [],
    outcome: null,
    inputLevel: vi.fn(() => 0.25),
    outputLevel: vi.fn(() => 0.3),
  }
  it("only signals confirmed results, with a distinct identity per receipt", () => {
    const first = { status: "completed" }
    expect(apertureResult({ ...voice, outcome: first })).toEqual({
      event: first,
      state: "success",
    })
    expect(apertureResult({ ...voice, outcome: { ...first } })?.event).not.toBe(
      first
    )
    expect(
      apertureResult({ ...voice, outcome: { status: "failed" } })?.state
    ).toBe("error")
    expect(apertureResult({ ...voice, error: "Disconnected" })?.state).toBe(
      "error"
    )
    expect(
      apertureResult({ ...voice, error: "Expired", expired: true })
    ).toBeNull()
    for (const status of [
      "unknown",
      "partial",
      "expired",
      "cancelled",
      "running",
      "awaiting_review",
    ]) {
      expect(apertureResult({ ...voice, outcome: { status } })).toBeNull()
    }
    expect(apertureResult(voice)).toBeNull()
  })
  it("returns to the current activity even if the last error is still displayed", () => {
    expect(apertureActivity({ ...voice, error: "Failed" })).toBe("listening")
    expect(apertureActivity({ ...voice, thinking: true, speaking: true })).toBe(
      "speaking"
    )
    expect(apertureLook(apertureActivity({ ...voice, busy: true }))).toBe(
      "thinking"
    )
    expect(apertureLook(apertureActivity({ ...voice, muted: true }))).toBe(
      "idle"
    )
  })
  it("opens for input, contracts for output, and ignores muted or inactive levels", () => {
    expect(speechLevel(voice)).toBeGreaterThan(0)
    expect(speechLevel({ ...voice, speaking: true, muted: true })).toBeLessThan(
      0
    )
    voice.inputLevel.mockClear()
    for (const change of [
      { capturePaused: true },
      { muted: true },
      { textOnly: true },
      { connected: false },
    ]) {
      expect(speechLevel({ ...voice, ...change })).toBe(0)
    }
    expect(voice.inputLevel).not.toHaveBeenCalled()
    expect(speechLevel({ ...voice, inputLevel: () => 0.01 })).toBe(0)
    expect(speechLevel({ ...voice, inputLevel: () => NaN })).toBe(0)
    expect(speechLevel({ ...voice, inputLevel: () => 2 })).toBe(1)
  })
  it("reduces detail after sustained misses, then waits for stable recovery", () => {
    const sample = adaptiveQuality()
    const frames = (n: number, ms: number) =>
      Array.from({ length: n }, () => sample(ms)).at(-1)
    expect(sample(150)).toBe(quality[2])
    expect(frames(30, 16)).toBe(quality[2])
    expect(frames(25, 33)).toBe(quality[1])
    expect(frames(40, 65)).toBe(quality[0])
    expect(frames(200, 16)).toBe(quality[0])
    expect(frames(200, 16)).toBe(quality[1])
    expect(frames(400, 16)).toBe(quality[2])
  })
})
