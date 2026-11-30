import type { MetadataRoute } from "next"

import { webManifest } from "@verzo/ui/lib/pwa"

export default function manifest(): MetadataRoute.Manifest {
  return webManifest({
    name: "Sayla Till",
    shortName: "Till",
    // "/" only redirects here, and a redirect can't be served offline.
    startUrl: "/sale",
    themeColor: "#111a19",
    backgroundColor: "#f6f7f5",
  })
}
