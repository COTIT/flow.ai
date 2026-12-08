import "server-only"

import { cache } from "react"
import { headers } from "next/headers"

import { SEARCH_HEADER } from "./shop-path"
import { listCategories, listProducts } from "./storefront"

export type QueryValue = string | string[]

/** Per-request memo: the shop layout, generateMetadata and the page share one read. */
export const readCatalogue = cache(
  async (page: number, category?: QueryValue) => {
    const categories = await listCategories()
    const chosen = category
      ? categories.find((c) => c.id === category)
      : undefined
    const unknown = Boolean(category) && !chosen
    const products = unknown ? null : await listProducts(page, chosen?.id)
    return { categories, chosen, unknown, products }
  }
)

export const pageNumber = (page?: QueryValue) =>
  Math.max(1, Number.parseInt(page?.toString() ?? "", 10) || 1)

/** The catalogue the visible URL asks for (layouts get no search params). */
export async function readRequestedCatalogue() {
  const query = new URLSearchParams((await headers()).get(SEARCH_HEADER) ?? "")
  return readCatalogue(
    pageNumber(query.get("page") ?? undefined),
    query.get("category") ?? undefined
  )
}
