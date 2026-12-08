import type { Metadata } from "next"
import { getTranslations } from "next-intl/server"

import { PageSnapshot } from "@/components/page-snapshot"
import { ProductView, type ProductData } from "@/components/product-view"
import { ShopJsonLd } from "@/components/shop-json-ld"
import { publicProductImage } from "@/lib/product-image"
import { productSchema } from "@/lib/product-schema"
import { pageMetadata } from "@/lib/seo"
import { getLot, getProduct } from "@/lib/storefront"
import { getShopBase } from "@/lib/shop-scope"
import { shopPath } from "@/lib/shop-path"

type Props = { params: Promise<{ id: string }> }

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { id } = await params
  const product = await getProduct(id)
  const base = await getShopBase()
  const url = shopPath(base, `/products/${product.id}`)
  const description =
    product.short_description ?? product.description?.slice(0, 160) ?? undefined
  if (!base)
    return pageMetadata(url, {
      title: product.name,
      description,
      image: publicProductImage(product),
    })
  return {
    title: product.name,
    description,
    alternates: { canonical: url },
    openGraph: {
      title: product.name,
      description,
      url,
    },
  }
}

/** The product: fetched here, drawn by the shared view, saved for a quick revisit. */
export default async function ProductPage({ params }: Props) {
  const base = await getShopBase()
  const { id } = await params
  const [t, product] = await Promise.all([getTranslations(), getProduct(id)])
  // An unpublished code (404) or failing read leaves the scoped fallback available.
  const lot = product.passport
    ? await getLot(product.passport.public_code).catch(() => null)
    : null
  const data: ProductData = { product, lot }

  return (
    <>
      {!base && <ShopJsonLd data={productSchema(product, t("nav.shop"))} />}
      <ProductView data={data} base={base} />
      <PageSnapshot kind="product" data={data} />
    </>
  )
}
