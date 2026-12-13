"use client"
import { useState } from "react"
import { useTranslations } from "next-intl"
import {
  ArrowDown,
  ArrowUp,
  Plus,
  SlidersHorizontal,
  Trash2,
  RotateCcw,
} from "lucide-react"
import { useVoice } from "@verzo/voice/components/provider"
import { Button } from "@verzo/ui/components/button"
import type {
  FlowMetric,
  FlowComponentType,
  FlowPeriod,
} from "@verzo/api-client/model"
import { usePreference } from "@/components/frame/preferences"
import { Noticed } from "@/components/home/noticed"
import { useScenes } from "@/components/scenes/scene-view"
import { componentFor } from "@/components/registry"
import { useAttention, useRefreshOnOutcome } from "@/lib/use-scene-data"
import {
  metrics,
  periods,
  types,
  tile,
  readTiles,
  propose,
  type Tile,
} from "@/lib/dashboard"

export default function Dashboard() {
  const list = useScenes()
  const summary = useAttention()
  const saved = usePreference("dashboard")
  const t = useTranslations()
  useRefreshOnOutcome()
  const data = summary.data?.data
  const allowed = metrics.filter((metric) =>
    metric.startsWith("sales.")
      ? list.data?.data.some((scene) =>
          scene.config.components.some(
            (c) => c.metric === metric && !scene.restricted.includes(c.id)
          )
        )
      : metric.startsWith("orders.")
        ? !!data?.orders
        : metric.startsWith("stock.")
          ? !!data?.stock
          : !!data?.invoices
  )
  return (
    <div className="sf-dashboard">
      <Noticed />
      {list.isError || summary.isError ? (
        <Button
          variant="outline"
          onClick={() => {
            void list.refetch()
            void summary.refetch()
          }}
        >
          {t("flow.error")} · {t("flow.retry")}
        </Button>
      ) : null}
      {!saved.key || list.isPending || summary.isPending ? (
        <p role="status">{t("history.loading")}</p>
      ) : allowed.length ? (
        <Editor
          key={saved.key + allowed.join()}
          saved={saved}
          allowed={allowed}
        />
      ) : (
        <p>{t("scenes.restricted")}</p>
      )}
    </div>
  )
}
function Editor({
  allowed,
  saved,
}: {
  allowed: FlowMetric[]
  saved: ReturnType<typeof usePreference>
}) {
  const t = useTranslations()
  const voice = useVoice()
  const last = [...voice.messages]
    .reverse()
    .find((r) => r.role === "user" && !r.historical)?.text
  const [draft, set] = useState<Tile[] | null>(null)
  const [index, select] = useState(0)
  const [prompt, write] = useState("")
  const [message, say] = useState("")
  const rows = draft ?? readTiles(saved.value, allowed)
  const item = rows[index] ?? rows[0]!
  const label = (metric: FlowMetric) =>
    t("scenes.metric." + metric.replace(".", "_"))
  function edit(next: Tile[], i = 0) {
    set(next)
    select(i)
    say("")
  }
  function patch(change: Partial<Tile>) {
    edit(
      rows.map((x) => (x === item ? { ...x, ...change } : x)),
      index
    )
  }
  function move(by: number) {
    const next = [...rows]
    next.splice(index, 1)
    next.splice(index + by, 0, item)
    edit(next, index + by)
  }
  return (
    <>
      <div className="sf-heading">
        <h1>{t("design.dashboard")}</h1>
        <Button variant="outline" onClick={() => edit(rows)}>
          <SlidersHorizontal />
          {t("design.customize")}
        </Button>
      </div>
      <form
        className="sf-command"
        onSubmit={(e) => {
          e.preventDefault()
          const result = propose(rows, allowed, prompt)
          if (result) {
            edit(result)
            write("")
          } else say(t("design.unknown"))
        }}
      >
        <input
          aria-label={t("design.prompt")}
          placeholder={t("design.prompt")}
          value={prompt}
          onChange={(e) => write(e.target.value)}
        />
        <Button
          type="submit"
          size="icon"
          disabled={!prompt.trim()}
          aria-label={t("design.preview")}
        >
          <ArrowUp />
        </Button>
      </form>
      {allowed.includes("sales.gross") && (
        <button
          className="text-left text-xs text-muted-foreground"
          onClick={() => write(t("design.example"))}
        >
          {t("design.example")}
        </button>
      )}
      {last && propose(rows, allowed, last) && (
        <button
          className="text-left text-sm underline"
          onClick={() => write(last)}
        >
          {t("design.preview")} · {last}
        </button>
      )}
      <span role="status">{message}</span>
      {draft && (
        <section className="sf-editor">
          <div className="sf-heading">
            <h2>{t("design.preview")}</h2>
            <Button
              variant="ghost"
              onClick={() => edit(readTiles(null, allowed))}
            >
              <RotateCcw />
              {t("design.reset")}
            </Button>
          </div>
          <div>
            {rows.map((x, i) => (
              <Button
                key={x.metric}
                variant="outline"
                aria-pressed={x === item}
                onClick={() => select(i)}
              >
                {label(x.metric)}
              </Button>
            ))}
            {allowed
              .filter((m) => !rows.some((x) => x.metric === m))
              .map((m) => (
                <Button
                  key={m}
                  variant="ghost"
                  onClick={() => edit([...rows, tile(m)], rows.length)}
                >
                  <Plus />
                  {label(m)}
                </Button>
              ))}
          </div>
          <div>
            {item.metric.startsWith("sales.") && (
              <>
                <select
                  aria-label={t("design.chart")}
                  value={item.type}
                  onChange={(e) =>
                    patch({ type: e.target.value as FlowComponentType })
                  }
                >
                  {types.map((v) => (
                    <option key={v} value={v}>
                      {t("design." + v)}
                    </option>
                  ))}
                </select>
                <select
                  aria-label={t("design.period")}
                  value={item.period}
                  onChange={(e) =>
                    patch({ period: e.target.value as FlowPeriod })
                  }
                >
                  {periods.map((v) => (
                    <option key={v} value={v}>
                      {t("scenes.period." + v)}
                    </option>
                  ))}
                </select>
              </>
            )}
            <label>
              <input
                type="checkbox"
                checked={item.wide}
                onChange={(e) => patch({ wide: e.target.checked })}
              />{" "}
              {t("design.wide")}
            </label>
            <Button
              variant="outline"
              aria-label={t("design.up")}
              disabled={!index}
              onClick={() => move(-1)}
            >
              <ArrowUp />
            </Button>
            <Button
              variant="outline"
              aria-label={t("design.down")}
              disabled={index === rows.length - 1}
              onClick={() => move(1)}
            >
              <ArrowDown />
            </Button>
            <Button
              variant="outline"
              aria-label={t("design.remove")}
              disabled={rows.length === 1}
              onClick={() => edit(rows.filter((x) => x !== item))}
            >
              <Trash2 />
            </Button>
          </div>
          <div>
            <Button
              onClick={() => {
                saved.save(JSON.stringify(rows))
                set(null)
                say(t("design.saved"))
              }}
            >
              {t("design.save")}
            </Button>
            <Button
              variant="ghost"
              onClick={() => {
                set(null)
                say("")
              }}
            >
              {t("scenes.cancel")}
            </Button>
          </div>
        </section>
      )}
      <div className="sf-charts">
        {rows.map((x) => {
          const Widget = componentFor(x.type)
          return Widget ? (
            <div key={x.metric} data-wide={x.wide}>
              <Widget
                restricted={false}
                component={{
                  id: x.metric.replace(".", "-"),
                  type: x.type,
                  metric: x.metric,
                  period: x.period,
                }}
              />
            </div>
          ) : null
        })}
      </div>
    </>
  )
}
