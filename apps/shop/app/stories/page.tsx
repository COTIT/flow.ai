import type { Metadata } from "next"
import { getTranslations } from "next-intl/server"

import { StoriesView } from "@/components/stories-view"
import { pageMetadata } from "@/lib/seo"

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("stories")
  return pageMetadata("/stories", { title: t("tag"), description: t("lead") })
}

export default function StoriesPage() {
  return <StoriesView />
}
