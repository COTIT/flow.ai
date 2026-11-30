import type { MetadataRoute } from "next"

import { webManifest } from "@verzo/ui/lib/pwa"

export default function manifest(): MetadataRoute.Manifest {
  return webManifest({
    name: "Sayla Office",
    shortName: "Office",
    themeColor: "#111a19",
    backgroundColor: "#f6f7f5",
  })
}
