import { useTranslations } from "next-intl"
import { Skeleton } from "@sayla/ui/components/skeleton"

export default function Loading() {
  const t = useTranslations("common")
  return (
    <div role="status" data-route-loading className="flex flex-col gap-4">
      <span className="sr-only">{t("loading")}</span>
      <Skeleton className="h-8 w-56 max-w-full" />
      <Skeleton className="h-40 w-full rounded-2xl" />
    </div>
  )
}
