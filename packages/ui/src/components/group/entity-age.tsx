"use client"

import { Badge } from "../badge"

/** One entity's part of a group run (contracts §16.4 `GroupRunSource`). */
export type EntityAgeSource = {
  entity_id: string
  entity_label: string
  status: string
  reason: string | null
  as_of: string | null
}

type Translate = ((key: string, values?: Record<string, string>) => string) & {
  has?: (key: string) => boolean
}

/**
 * "Data as of" per entity for every wave-2 group answer: each entity's read time, or why its
 * data is missing. Texts from `group.age.*` (`asOf`, `reading`, `reason.<code>`).
 */
export function EntityAge({
  sources,
  t,
  locale,
}: {
  sources: EntityAgeSource[]
  t: Translate
  locale: string
}) {
  const when = (iso: string) =>
    new Intl.DateTimeFormat(locale, {
      dateStyle: "medium",
      timeStyle: "short",
    }).format(new Date(iso))
  return (
    <ul className="flex flex-col gap-1 text-sm" data-testid="entity-age">
      {sources.map((s) => {
        const reason = s.reason ? `age.reason.${s.reason}` : null
        return (
          <li key={s.entity_id} className="flex flex-wrap items-center gap-2">
            <span className="font-medium">{s.entity_label}</span>
            {s.as_of ? (
              <span className="text-muted-foreground">
                {t("age.asOf", { when: when(s.as_of) })}
              </span>
            ) : s.status === "running" ? (
              <span className="text-muted-foreground">{t("age.reading")}</span>
            ) : null}
            {reason && (
              <Badge
                variant={s.status === "failed" ? "destructive" : "outline"}
              >
                {t.has && !t.has(reason) ? t("age.reason.unknown") : t(reason)}
              </Badge>
            )}
          </li>
        )
      })}
    </ul>
  )
}
