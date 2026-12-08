"use client"

import { CachedPage } from "@/components/cached-page"
import { CatalogueView, type CatalogueData } from "@/components/catalogue-view"
import { CatalogueSkeleton } from "@/components/skeletons"

export default function Loading() {
  return (
    <CachedPage<CatalogueData>
      kinds={["catalogue"]}
      view={(data) => <CatalogueView data={data} />}
      skeleton={<CatalogueSkeleton />}
    />
  )
}
