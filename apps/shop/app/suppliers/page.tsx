import type { Metadata } from "next"
import { getTranslations } from "next-intl/server"

import { SuppliersView } from "@/components/suppliers-view"
import { pageMetadata } from "@/lib/seo"

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("suppliers")
  return pageMetadata("/suppliers", { title: t("tag"), description: t("lead") })
}

export default function SuppliersPage() {
  return <SuppliersView />
}
