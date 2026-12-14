"use client"
import { useEffect, useState } from "react"
import { useTranslations } from "next-intl"
import { Button } from "@sayla/ui/components/button"
const scenes = [
  "boutique-wearer-pov",
  "warehouse-perspective",
  "office-perspective",
]
export default function Glass() {
  const t = useTranslations("design")
  const [scene, select] = useState(0)
  const [step, set] = useState(0)
  useEffect(() => {
    function clear(e: KeyboardEvent) {
      if (e.key === "Escape") set(0)
    }
    window.addEventListener("keydown", clear)
    return () => window.removeEventListener("keydown", clear)
  }, [])
  return (
    <section className="sf-glass">
      <h1>Sayla Glass</h1>
      <p>{t("simulation")}</p>
      <div>
        {scenes.map((v, i) => (
          <Button
            variant="outline"
            key={v}
            aria-pressed={scene === i}
            onClick={() => {
              select(i)
              set(0)
            }}
          >
            {t("role" + i)}
          </Button>
        ))}
      </div>
      <section
        aria-live="polite"
        style={{ backgroundImage: `url(/sayla/${scenes[scene]}.jpg)` }}
      >
        {step === 1 ? (
          <strong>
            <span className="sf-wave" aria-hidden>
              <i />
              <i />
              <i />
              <i />
              <i />
            </span>
            {t("listening")}
          </strong>
        ) : step === 2 ? (
          <p>{t("question" + scene)}</p>
        ) : step === 3 ? (
          <div>
            {scene === 0 && <span className="sf-jacket" />}
            {t("answer" + scene)}
          </div>
        ) : null}
      </section>
      <div>
        <Button onClick={() => set((step + 1) % 4)}>{t("step" + step)}</Button>
        <Button variant="ghost" onClick={() => set(0)}>
          {t("clear")}
        </Button>
      </div>
      <p>{t("question" + scene)}</p>
    </section>
  )
}
