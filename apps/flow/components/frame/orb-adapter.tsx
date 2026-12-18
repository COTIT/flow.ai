"use client"

import { useEffect, useEffectEvent, useRef, useState } from "react"
import { useTranslations } from "next-intl"
import { useMotionAllowed } from "@sayla/ui/components/island"
import { useVoice } from "@sayla/voice/components/provider"
import {
  apertureActivity,
  apertureLook,
  apertureResult,
  looks,
  RESULT_MS,
  speechLevel,
} from "@/lib/aperture"

// Remember the receipt, not just its status. Two consecutive saves can both succeed.
function useResult(voice: ReturnType<typeof useVoice>) {
  const result = apertureResult(voice)
  const event = result?.event ?? null
  const [previous, setPrevious] = useState(event)
  const [flash, setFlash] = useState(result)
  if (event !== previous) {
    setPrevious(event)
    if (result || !voice.connected) setFlash(result)
  }
  useEffect(() => {
    if (!flash) return
    const timer = setTimeout(() => setFlash(null), RESULT_MS)
    return () => clearTimeout(timer)
  }, [flash])
  return flash?.state
}

export function OrbVisual() {
  const t = useTranslations()
  const voice = useVoice()
  const result = useResult(voice)
  const state = result ?? apertureActivity(voice)
  const look = apertureLook(state)
  const motion = useMotionAllowed()
  const canvas = useRef<HTMLCanvasElement>(null)
  const [ready, setReady] = useState(false)
  const sample = useEffectEvent(() => ({ look, level: speechLevel(voice) }))

  useEffect(() => {
    const target = canvas.current
    if (!motion || !target) return
    let disposed = false
    let renderer:
      | ReturnType<typeof import("./aperture-renderer").createAperture>
      | undefined
    let loading = false
    let visible = false
    const fallback = () => {
      renderer?.dispose()
      renderer = undefined
      if (!disposed) setReady(false)
    }
    const update = () => {
      if (disposed) return
      const active = visible && !document.hidden
      if (renderer) return renderer.visible(active)
      if (!active || loading) return
      loading = true
      void import("./aperture-renderer")
        .then(({ createAperture }) => {
          if (disposed) return
          renderer = createAperture(
            target,
            () => sample(),
            () => setReady(true),
            fallback
          )
          update()
        })
        .catch(fallback)
    }
    const observer = new IntersectionObserver(([entry]) => {
      visible = Boolean(entry?.isIntersecting && entry.intersectionRect.width)
      update()
    })
    observer.observe(target)
    document.addEventListener("visibilitychange", update)
    return () => {
      disposed = true
      setReady(false)
      observer.disconnect()
      document.removeEventListener("visibilitychange", update)
      fallback()
    }
  }, [motion])

  return (
    <div
      data-sayla-orb=""
      data-state={state}
      style={
        { "--iris": looks[look].slice(4).join(",") } as React.CSSProperties
      }
      data-still={!motion || !ready}
      className="sf-aperture"
    >
      {motion && <canvas ref={canvas} aria-hidden="true" />}
      <span role="status" aria-live="polite" className="sayla-orb-label">
        {state === "success"
          ? t("task.states.completed")
          : t(`shell.orb.${state}`)}
      </span>
    </div>
  )
}
