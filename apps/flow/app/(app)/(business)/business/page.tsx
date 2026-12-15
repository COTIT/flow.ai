"use client"

import { useContext } from "react"
import { OfficeOrigin } from "@sayla/ui/components/office-origin"
import { OfficeLink } from "@/components/office-link"
import { flowHref } from "@/lib/links"
import {
  flatten,
  navTree,
} from "../../../../../office/components/nav/nav-items"
import Link from "next/link"
import { useTranslations } from "next-intl"
import { businessPages } from "@/lib/business"
import { rightFor, useRights } from "../../../../../office/lib/can"

export default function Business() {
  const t = useTranslations()
  const rights = useRights()
  const office = useContext(OfficeOrigin)
  const protectedItems = flatten(navTree).filter(({ href }) => {
    const right = rightFor(href)
    return (
      right &&
      rights.may(right) &&
      flowHref(href, office ?? null).startsWith("http")
    )
  })
  return (
    <>
      <h1 className="text-2xl font-semibold">{t("navx.business")}</h1>
      <nav
        aria-label={t("navx.business")}
        className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3"
      >
        {Object.entries(businessPages).map(([path, label]) => {
          const right = rightFor(path)
          if (right && !rights.may(right)) return null
          return (
            <Link
              key={path}
              href={path}
              prefetch={false}
              className="rounded-xl border bg-card p-4 font-medium hover:bg-muted"
            >
              {t(label)}
            </Link>
          )
        })}
      </nav>
      {office && protectedItems.length > 0 && (
        <>
          <h2 className="text-xl font-semibold">
            {t("flow.chat.secureTitle")}
          </h2>
          <p>{t("flow.chat.officeSignIn")}</p>
          <nav
            aria-label={t("flow.chat.openInOffice")}
            className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3"
          >
            {protectedItems.map(({ href, label }) => (
              <OfficeLink
                key={href}
                href={office + href}
                className="flex min-h-11 items-center gap-2 rounded-xl border bg-card p-4 text-start font-medium hover:bg-muted"
              >
                {t(label)}
              </OfficeLink>
            ))}
          </nav>
        </>
      )}
    </>
  )
}
