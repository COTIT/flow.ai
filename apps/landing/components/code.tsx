"use client"

import { useRef, useState } from "react"
import { Copy, Check } from "lucide-react"
import { Button } from "@sayla/ui/components/button"
import type { Lang } from "@/lib/site"

export function Code({
  lang,
  label,
  children,
}: {
  lang: Lang
  label: string
  children: string
}) {
  const [status, set] = useState<"idle" | "copied" | "select">("idle")
  const ref = useRef<HTMLElement>(null)
  async function copy() {
    try {
      await navigator.clipboard.writeText(children)
      set("copied")
    } catch {
      if (ref.current) window.getSelection()?.selectAllChildren(ref.current)
      set("select")
    }
  }
  const labels = {
    en: { idle: "Copy", copied: "Copied", select: "Copy selection" },
    nl: { idle: "Kopiëren", copied: "Gekopieerd", select: "Kopieer selectie" },
    sw: { idle: "Nakili", copied: "Imenakiliwa", select: "Nakili maandishi" },
  }
  return (
    <div className="snippet">
      <div>
        <span>{label}</span>
        <Button variant="ghost" onClick={copy} onBlur={() => set("idle")}>
          {status === "copied" ? <Check /> : <Copy />}
          <span role="status">{labels[lang][status]}</span>
        </Button>
      </div>
      <pre>
        <code ref={ref}>{children}</code>
      </pre>
    </div>
  )
}
