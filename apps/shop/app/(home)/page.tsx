import type { Metadata } from "next"
import { redirect } from "next/navigation"
import { getTranslations } from "next-intl/server"

import { HomeView, type HomeData } from "@/components/home-view"
import { PageSnapshot } from "@/components/page-snapshot"
import { ShopJsonLd } from "@/components/shop-json-ld"
import { PHOTOS } from "@/lib/photos"
import { pageMetadata, websiteSchema } from "@/lib/seo"
import { getPublishedDesign } from "@/lib/storefront-design"
import { getShopBase } from "@/lib/shop-scope"
import { listCategories, listProducts } from "@/lib/storefront"
import { shopPath } from "@/lib/shop-path"
import ShopPage from "../shop/page"

export async function generateMetadata(): Promise<Metadata> {
  if (await getShopBase()) return {}
  const t = await getTranslations("app")
  const title = t("title")
  return {
    ...(await pageMetadata("/", {
      title,
      description: t("tagline"),
      image: PHOTOS.landscape.src,
    })),
    title: { absolute: title },
  }
}

/** Home: fetched here, drawn by the shared view, saved for a quick revisit. */
export default async function HomePage({
  searchParams,
}: {
  searchParams: Promise<{ page?: string }>
}) {
  const { page } = await searchParams
  const base = await getShopBase()
  if (page) redirect(shopPath(base, `/shop?page=${encodeURIComponent(page)}`))

  const design = await getPublishedDesign()
  // A scoped shop without a published design opens on its catalogue.
  if (!design && base) return <ShopPage searchParams={Promise.resolve({})} />

  const data: HomeData = design
    ? { mode: "design", design }
    : await Promise.all([listCategories(), listProducts(1)]).then(
        ([categories, first]) => ({
          mode: "legacy",
          legacy: { categories, products: first.data },
        })
      )
  return (
    <>
      {base ? null : (
        <ShopJsonLd
          data={websiteSchema((await getTranslations("app"))("title"))}
        />
      )}
      <HomeView data={data} base={base} />
      <PageSnapshot kind="home" data={data} />
    </>
  )
}
