import type { Metadata } from "next"
import { getTranslations } from "next-intl/server"

import { CatalogueView, type CatalogueData } from "@/components/catalogue-view"
import { PageSnapshot } from "@/components/page-snapshot"
import { pageNumber, readCatalogue, type QueryValue } from "@/lib/catalogue"
import { listCategories } from "@/lib/storefront"
import { cataloguePath, pageMetadata } from "@/lib/seo"
import { getShop, getShopBase } from "@/lib/shop-scope"
import { shopNoindex } from "@/lib/site-origin"

type Props = {
  searchParams: Promise<{ page?: QueryValue; category?: QueryValue }>
}

export async function generateMetadata({
  searchParams,
}: Props): Promise<Metadata> {
  const { category, page } = await searchParams
  const t = await getTranslations()
  if (await getShopBase()) {
    const chosen = category
      ? (await listCategories()).find((c) => c.id === category)
      : undefined
    return { title: chosen?.name ?? t("catalog.title") }
  }

  const { chosen, products } = await readCatalogue(pageNumber(page), category)
  const title = chosen?.name ?? t("catalog.title")
  const validPage =
    page === undefined ||
    (typeof page === "string" &&
      /^\d+$/.test(page) &&
      Number.isSafeInteger(Number(page)) &&
      Number(page) > 0)

  if (
    !validPage ||
    !products?.data.length ||
    products.meta.current_page > products.meta.last_page
  )
    return { title, robots: { index: false, follow: !shopNoindex() } }

  return pageMetadata(cataloguePath(products.meta.current_page, chosen?.id), {
    title,
    description: chosen?.description ?? t("app.tagline"),
  })
}

/** The catalogue: fetched here, drawn by the shared view, saved for a quick revisit. */
export default async function ShopPage({ searchParams }: Props) {
  const params = await searchParams
  const { categories, chosen, unknown, products } = await readCatalogue(
    pageNumber(params.page),
    params.category
  )
  const shop = await getShop()
  const data: CatalogueData = {
    categories,
    chosen,
    unknown,
    products,
    shopName: shop?.name ?? null,
  }
  return (
    <>
      <CatalogueView data={data} />
      <PageSnapshot kind="catalogue" data={data} />
    </>
  )
}
