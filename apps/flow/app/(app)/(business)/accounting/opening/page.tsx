"use client"

import { OfficeLink } from "@/components/office-link"
import { useContext } from "react"
import { useTranslations } from "next-intl"
import { OfficeOrigin } from "@sayla/ui/components/office-origin"

export default function Opening() {
  const office = useContext(OfficeOrigin)
  const t = useTranslations()
  return (
    <>
      <h1 className="text-xl font-semibold">{t("opening.title")}</h1>
      <p>
        Office → {t("nav.accounting")} → {t("accounting.sections.opening")}
      </p>
      {office && (
        <OfficeLink
          className="inline-flex min-h-11 items-center underline"
          href={office + "/accounting/opening"}
        >
          {t("opening.title")} · Office
        </OfficeLink>
      )}
    </>
  )
}
