"use client"

import { CachedPage } from "@/components/cached-page"
import { ProductView, type ProductData } from "@/components/product-view"
import { ProductSkeleton } from "@/components/skeletons"

export default function Loading() {
  return (
    <CachedPage<ProductData>
      kinds={["product"]}
      view={(data, _, base) => <ProductView data={data} base={base} cached />}
      skeleton={<ProductSkeleton />}
    />
  )
}
