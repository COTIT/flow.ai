"use client"

import { useEffect, useRef, useState } from "react"
import {
  ArrowDown,
  ArrowRight,
  ArrowLeft,
  ChevronsDown,
  Volume2,
  VolumeX,
  AudioLines,
  CornerDownRight,
  ScanEye,
  Fingerprint,
  Mic,
  Radio,
  ScanLine,
  ChevronRight,
} from "lucide-react"
import type { Lang, Text, Tour } from "@/lib/site"
import type * as Graphics from "../graphics/viewer"
type Viewer = ReturnType<typeof Graphics.mount>

const number = (i: number) => String(i + 1).padStart(2, "0")
const symbols = [ScanEye, Fingerprint, Mic, Radio, ScanLine]
function ComponentMarker({
  scene,
  label,
  action,
  advance,
}: {
  scene: number
  label: string
  action: string
  advance: () => void
}) {
  const Symbol = symbols[scene - 1]!
  const round = scene === 1 || scene === 3
  return (
    <button
      className="locator"
      aria-label={label + " · " + action}
      onClick={advance}
    >
      <span className="sight" aria-hidden="true">
        {round ? (
          <svg viewBox="0 0 128 128" fill="none">
            <circle cx="64" cy="64" r="51" stroke="white" strokeOpacity=".68" />
            <circle
              className="dial"
              cx="64"
              cy="64"
              r="56"
              stroke="white"
              strokeWidth="4"
              strokeDasharray="1 4.498"
            />
            <circle
              className="arc"
              cx="64"
              cy="64"
              r="51"
              pathLength="100"
              strokeWidth="3"
              strokeDasharray="12 13"
              strokeDashoffset="-6.5"
            />
            <path
              stroke="white"
              strokeWidth="2"
              d="M64 0v14 M64 114v14 M0 64h14 M114 64h14"
            />
          </svg>
        ) : (
          <span className="brackets">
            <i />
            <i />
            <i />
            <i />
          </span>
        )}
      </span>
      <span className="lead" aria-hidden="true">
        <svg viewBox="0 0 80 80" preserveAspectRatio="none" fill="none">
          <path
            stroke="#121713"
            strokeOpacity=".55"
            strokeWidth="3"
            d="M0 1 H22 L79 58 V80"
          />
          <path
            className="trace"
            pathLength="1"
            stroke="white"
            strokeWidth="1.5"
            d="M79 80 V58 L22 1 H0"
          />
        </svg>
      </span>
      <span className="readout" aria-hidden="true">
        <Symbol />
        {label}
        <ChevronRight />
      </span>
    </button>
  )
}

export function Viewer({
  t,
  lang,
  tourCopy: v,
}: {
  t: Text
  tourCopy: Tour
  lang: Lang
}) {
  const tour = useRef<HTMLElement>(null)
  const canvas = useRef<HTMLCanvasElement>(null)
  const stage = useRef<HTMLDivElement>(null)
  const last = useRef(0)
  const [index, select] = useState(0)
  const [ready, setReady] = useState(false)
  const [speaking, speak] = useState(false)
  const [mute, setMute] = useState(false)
  const count = v.chapters.length
  const chapter = v.chapters[index]!
  const detail = index > 0
  const synth = useRef<SpeechSynthesisUtterance | null>(null)
  const tap = index === 2
  const poster = index + (index === 5 ? ".svg" : ".webp")
  function stop() {
    if (synth.current) {
      synth.current = null
      window.speechSynthesis?.cancel()
      speak(false)
    }
  }
  function listen() {
    if (speaking) {
      stop()
      return
    }
    if (!window.speechSynthesis || !window.SpeechSynthesisUtterance) {
      setMute(true)
      return
    }
    const speech = new SpeechSynthesisUtterance(
      [chapter.line, chapter.reply].filter(Boolean).join(" ")
    )
    speech.lang = { en: "en-US", nl: "nl-NL", sw: "sw-KE" }[lang]
    const local = speechSynthesis
      .getVoices()
      .find((x) => x.localService && x.lang.slice(0, 2) === lang)
    if (!local) {
      setMute(true)
      return
    }
    speech.voice = local
    synth.current = speech
    speech.onend = () => {
      if (synth.current === speech) {
        synth.current = null
        speak(false)
      }
    }
    speech.onerror = () => {
      if (synth.current === speech) {
        synth.current = null
        setMute(true)
        speak(false)
      }
    }
    speak(true)
    window.speechSynthesis.speak(speech)
  }
  function go(i: number) {
    const root = tour.current,
      box = stage.current
    if (!root || !box) return
    stop()
    if (i >= count) {
      document.getElementById("products")?.scrollIntoView()
      return
    }
    const y =
      window.scrollY +
      root.getBoundingClientRect().top +
      ((root.offsetHeight - box.offsetHeight) * i) / (count - 1)
    window.scrollTo({
      top: y,
      behavior: matchMedia("(prefers-reduced-motion: reduce)").matches
        ? "instant"
        : "smooth",
    })
  }
  useEffect(() => {
    const root = tour.current!,
      box = stage.current!,
      el = canvas.current!
    let closed = false,
      frame = 0,
      api: Viewer = null,
      current = 0
    const lose = () => {
      if (!closed) setReady(false)
    }
    const sync = () => {
      frame = 0
      const d = root.getBoundingClientRect()
      const p = Math.min(
        count - 1,
        Math.max(
          0,
          (-d.top / Math.max(1, d.height - box.offsetHeight)) * (count - 1)
        )
      )
      const next = Math.round(p)
      if (next !== current || d.bottom < 0) {
        if (synth.current) {
          synth.current = null
          window.speechSynthesis?.cancel()
          speak(false)
        }
        current = next
        select(next)
        setMute(false)
      }
      if (p !== last.current) {
        last.current = p

        box.style.setProperty(
          "--focus",
          String(1 - Math.min(1, Math.max(0, (Math.abs(p - next) - 0.16) * 4)))
        )
        box.style.setProperty(
          "--marker-visibility",
          Math.abs(p - next) >= 0.4 ? "hidden" : "visible"
        )
        api?.seek(p)
      }
    }
    function schedule() {
      if (!frame) frame = requestAnimationFrame(sync)
    }
    sync()
    window.speechSynthesis?.getVoices()
    import("../graphics/viewer")
      .then(({ mount }) => {
        if (closed) return
        api = mount(el, lose, box)
        if (api) {
          api.seek(last.current)
          setReady(true)
        }
      })
      .catch(lose)
    window.addEventListener("scroll", schedule, { passive: true })
    window.addEventListener("resize", schedule)
    return () => {
      closed = true
      cancelAnimationFrame(frame)
      window.removeEventListener("scroll", schedule)
      window.removeEventListener("resize", schedule)
      if (synth.current) window.speechSynthesis?.cancel()
      api?.dispose()
    }
  }, [count])
  return (
    <section aria-label="Sayla Glass" id="glass" ref={tour} className="tour">
      <noscript>
        <style>
          {
            ".tour{height:auto}.theater{position:relative}.deck-controls,.cue{display:none}.tour .sr-only{position:static;width:auto;height:auto;white-space:normal;clip-path:none;margin:5%;padding:1em}.tour .sr-only p{margin-bottom:1em}"
          }
        </style>
      </noscript>
      <div
        className="theater"
        ref={stage}
        data-ready={ready}
        data-scene={index}
        data-detail={detail}
      >
        <div className="set">
          <picture>
            <source
              media="(max-aspect-ratio:94/100), (max-width:709px)"
              srcSet={"/assets/shot-m-" + poster}
            />
            <img
              src={"/assets/shot-" + poster}
              alt={chapter.label}
              aria-hidden={ready}
              className="still"
              fetchPriority="high"
            />
          </picture>
          <canvas
            aria-hidden={!ready}
            aria-label={chapter.label}
            ref={canvas}
            role="img"
          />
        </div>
        <div className="intro-shot" aria-hidden={detail}>
          <div className="instrument">
            <i />
            Sayla Glass <span>/</span> {t.pilot}
          </div>
          <h1>{v.chapters[0]!.title}</h1>
        </div>
        {detail && (
          <>
            <div className="chapter-meta">
              <span>Sayla Glass</span> / {t.pilot}
            </div>
            <button
              className="read-aloud"
              onClick={listen}
              disabled={mute}
              aria-pressed={speaking}
            >
              {speaking ? <VolumeX /> : <Volume2 />}
              {mute ? v.unavailable : speaking ? v.stop : v.hear}
            </button>
            <article className="caption" key={index} aria-live="polite">
              <div className="instrument">
                <i />
                {chapter.label}
              </div>
              <h2>{chapter.title}</h2>
              {tap ? (
                <button className="activate" onClick={() => go(3)}>
                  {chapter.line}
                  <ArrowRight />
                </button>
              ) : (
                <div className="dialogue">
                  <small>{v.example}</small>
                  <div>
                    <span>{v.actor}</span>
                    <p>{chapter.line}</p>
                  </div>
                  {chapter.reply ? (
                    <div>
                      <span>
                        <AudioLines />
                        Sayla
                      </span>
                      <p>{chapter.reply}</p>
                    </div>
                  ) : (
                    <div className="voice-line" aria-hidden="true">
                      {[
                        4, 10, 7, 15, 25, 12, 20, 32, 14, 19, 8, 17, 28, 23, 12,
                        17, 7, 10, 6,
                      ].map((height, i) => (
                        <i style={{ height }} key={i} />
                      ))}
                    </div>
                  )}
                </div>
              )}
              {index === count - 1 && (
                <a className="enter-flow" href="#demo">
                  {t.try}
                  <ArrowDown size={17} />
                </a>
              )}
            </article>
            {index <= 5 && (
              <ComponentMarker
                key={"marker-" + index}
                scene={index}
                label={chapter.label}
                action={tap ? chapter.line : v.next}
                advance={() => go(index + 1)}
              />
            )}
          </>
        )}
        {!detail && (
          <button className="cue" onClick={() => go(1)}>
            <ArrowDown />
            {v.scroll}
          </button>
        )}
        <div className="deck-controls">
          <a href="#products" className="bypass">
            {v.skip}
            <ChevronsDown />
          </a>
          <nav aria-label="Sayla Glass" className="timeline">
            {v.chapters.map((c, i) => (
              <button
                key={i}
                aria-label={c.label}
                title={c.label}
                aria-current={index === i ? "step" : undefined}
                onClick={() => go(i)}
              >
                <span />
              </button>
            ))}
          </nav>
          <div className="advance">
            <span>{number(index)} / 06</span>
            <button
              aria-label={v.prev}
              disabled={!index}
              onClick={() => go(index - 1)}
            >
              <ArrowLeft />
            </button>
            <button
              aria-label={index === count - 1 ? t.products : v.next}
              onClick={() => go(index + 1)}
            >
              {index === count - 1 ? <CornerDownRight /> : <ArrowRight />}
            </button>
          </div>
        </div>
      </div>
      <div className="sr-only">
        {v.chapters.map((c, i) => (
          <p key={i}>
            {c.label}. {c.line} {c.reply}
          </p>
        ))}
      </div>
    </section>
  )
}
