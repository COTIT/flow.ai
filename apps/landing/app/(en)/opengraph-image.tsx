import { ogImage, ogSize } from "@/lib/og-image"

// Same words as messages/en.json landing.ogAlt (a route file needs a plain value here).
export const alt = "Sayla. Say it. See it done."
export const size = ogSize
export const contentType = "image/png"

export default function Image() {
  return ogImage("en")
}
