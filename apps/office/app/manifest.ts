import type { MetadataRoute } from "next"

import { webManifest } from "@sayla/ui/lib/pwa"

export default function manifest(): MetadataRoute.Manifest {
  return webManifest({
    name: "Sayla Office",
    shortName: "Office",
    themeColor: "#171a19",
    backgroundColor: "#ffffff",
  })
}
