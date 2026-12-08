"use client"

import * as React from "react"
import {
  readImage,
  stableKey,
  startImageCache,
  storeImage,
  type ImageSize,
} from "@/lib/image-cache"

// How long to wait for IndexedDB before showing the plain link anyway.
const LOOKUP_MS = 300

/**
 * An <img> for a stored file (signed link). A small copy kept in IndexedDB shows with no
 * network request; otherwise the link shows as usual and a shrunk webp copy is saved in
 * the background for next time. Any failure keeps the plain link.
 */
export function CachedImage({
  src,
  size,
  ...props
}: Omit<React.ComponentProps<"img">, "src"> & {
  src: string | undefined
  size: ImageSize
}) {
  const key = src ? stableKey(src, size) : null
  const [shown, setShown] = React.useState<{ key: string; url: string }>()

  React.useEffect(() => {
    if (!key) return
    let live = true
    let url: string | undefined
    const plain = () =>
      live && setShown((now) => (now?.key === key ? now : { key, url: src! }))
    const timer = setTimeout(plain, LOOKUP_MS)
    startImageCache()
    readImage(key)
      .then((blob) => {
        if (!live) return
        if (blob) {
          url = URL.createObjectURL(blob)
          setShown({ key, url })
        } else {
          setShown({ key, url: src! })
          storeImage(src!, key, size).catch(() => {})
        }
      })
      .catch(plain)
      .finally(() => clearTimeout(timer))
    return () => {
      live = false
      clearTimeout(timer)
      if (url) URL.revokeObjectURL(url)
    }
    // Keyed on the file, not the link: every API answer re-signs `src` for the same file.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, size])

  return (
    <img
      {...props}
      src={key ? (shown?.key === key ? shown.url : undefined) : src}
      loading="lazy"
      decoding="async"
    />
  )
}
