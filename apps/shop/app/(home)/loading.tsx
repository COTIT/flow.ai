"use client"

import { CachedPage } from "@/components/cached-page"
import { CatalogueView, type CatalogueData } from "@/components/catalogue-view"
import { HomeView, type HomeData } from "@/components/home-view"
import { HomeSkeleton } from "@/components/skeletons"

// A scoped shop without a published design saves its home as a catalogue.
export default function Loading() {
  return (
    <CachedPage<HomeData | CatalogueData>
      kinds={["home", "catalogue"]}
      view={(data, kind, base) =>
        kind === "home" ? (
          <HomeView data={data as HomeData} base={base} />
        ) : (
          <CatalogueView data={data as CatalogueData} />
        )
      }
      skeleton={<HomeSkeleton />}
    />
  )
}
