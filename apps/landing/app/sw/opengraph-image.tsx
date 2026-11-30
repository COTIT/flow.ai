import { ogImage, ogSize } from "@/lib/og-image"

// Same words as messages/sw.json landing.ogAlt (a route file needs a plain value here).
export const alt = "Sayla. Sema. Ione ikifanyika."
export const size = ogSize
export const contentType = "image/png"

export default function Image() {
  return ogImage("sw")
}
