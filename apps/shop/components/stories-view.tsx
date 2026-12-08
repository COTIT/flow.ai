import Link from "next/link"
import { useTranslations } from "next-intl"
import { PaletteIcon } from "lucide-react"

import { buttonVariants } from "@verzo/ui/components/button"
import { cn } from "@verzo/ui/lib/utils"

import { PageIntro } from "@/components/page-intro"
import { StoryCard } from "@/components/story-card"
import { photo, type PhotoKey } from "@/lib/photos"
import { card, goldChip, h2, warm } from "@/lib/look"

const PEOPLE = ["illundo", "mary", "benard", "nafasi", "rachel"] as const

/** Whose photo AFM has; Rachel has none yet: her card keeps the initials. */
const PHOTO: Partial<Record<(typeof PEOPLE)[number], PhotoKey>> = {
  illundo: "illundo",
  mary: "mary",
  benard: "benard",
  nafasi: "nafasi",
}

/** Not async: the server page and loading.tsx render the same markup. */
export function StoriesView() {
  const t = useTranslations("stories")
  const tp = useTranslations("photos")
  return (
    <>
      <PageIntro label={t("tag")} title={t("title")} lead={t("lead")} />
      <h2 className="sr-only">{t("tag")}</h2>
      <ul className="grid gap-3 md:grid-cols-2 md:gap-5">
        {PEOPLE.map((k, i) => (
          <StoryCard
            key={k}
            name={t(`${k}.name`)}
            place={t(`${k}.place`)}
            body={t(`${k}.body`)}
            wide={i === 0}
            photo={PHOTO[k] && photo(PHOTO[k], tp(PHOTO[k]))}
          />
        ))}
      </ul>
      <section
        className={cn(
          card,
          warm,
          "items-start gap-3 md:flex-row md:items-center md:p-8"
        )}
      >
        <span className={cn(goldChip, "size-12 rounded-[14px]")}>
          <PaletteIcon aria-hidden className="size-6" />
        </span>
        <div className="flex-1">
          <h2 className={h2}>{t("artTitle")}</h2>
          <p className="text-muted-foreground">{t("artBody")}</p>
        </div>
        <Link
          href="/shop"
          data-slot="button"
          className={buttonVariants({ size: "lg" })}
        >
          {t("artCta")}
        </Link>
      </section>
    </>
  )
}
