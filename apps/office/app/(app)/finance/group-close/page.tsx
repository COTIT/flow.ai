"use client"

import * as React from "react"
import { useLocale, useTranslations } from "next-intl"
import { useRouter, useSearchParams } from "next/navigation"

import { useGroupCloseScreen } from "@verzo/api-client/group-close"
import { GroupCloseScreen } from "@verzo/ui/components/group/close-pack"
import type {
  ClosePackView,
  GroupAccountView,
  GroupEntityView,
} from "@verzo/ui/components/group/close-pack-types"
import { Skeleton } from "@verzo/ui/components/skeleton"
import { PageHead } from "@/components/list"

/** Group close pack (WF-12): is the month-end pack of every entity ready? */
export default function GroupClosePage() {
  const t = useTranslations("groupClose")
  return (
    <>
      <PageHead title={t("title")} description={t("intro")} />
      {/* `?pack=` picks the pack; the search params need a Suspense boundary on a static route */}
      <React.Suspense fallback={<Skeleton className="h-32" />}>
        <Body />
      </React.Suspense>
    </>
  )
}

function Body() {
  const t = useTranslations("groupClose")
  const locale = useLocale()
  const router = useRouter()
  // The pack on screen lives in the URL, so a reload or a shared link shows it again.
  const pack = useSearchParams().get("pack")
  const s = useGroupCloseScreen<
    GroupEntityView,
    GroupAccountView,
    ClosePackView
  >(pack, (id) => router.replace(`/finance/group-close?pack=${id}`))
  return <GroupCloseScreen s={s} t={t} locale={locale} />
}
