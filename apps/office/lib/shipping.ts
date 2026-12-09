/** Shipping display helpers: colours and safe links only; every rule is the API's. */

/** A signed label-file URL, opened only when it is plain http(s). */
export function safeFileUrl(url: string | null | undefined): string | null {
  if (!url) return null
  try {
    const u = new URL(url)
    return u.protocol === "https:" || u.protocol === "http:" ? url : null
  } catch {
    return null
  }
}

const tones: Record<string, "teal" | "gold" | "red" | "slate"> = {
  delivered: "teal",
  available_for_pickup: "teal",
  out_for_delivery: "gold",
  return_to_sender: "red",
  failure: "red",
  cancelled: "red",
  error: "red",
}

/** Badge colour of a carrier tracking status (docs/api/shipping.md); unknown ones stay neutral. */
export function trackingTone(status: string) {
  return tones[status] ?? "slate"
}

/** The buy answered 503: the API read the carrier back and found no postage, so buying again is safe. */
export function buyAgain(error: unknown): boolean {
  return (error as { response?: { status?: number } } | null)?.response?.status === 503
}
