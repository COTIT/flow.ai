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

type Reply = { response?: { status?: number; data?: { code?: string } } } | null

/** The API read the carrier back and found no postage (409 `check_done_no_postage`): buying again is safe. */
export function buyAgain(error: unknown): boolean {
  const r = (error as Reply)?.response
  return r?.status === 409 && r.data?.code === "check_done_no_postage"
}

/** 503 on a buy: the purchase is not confirmed yet. No Buy again; the next buy checks first. */
export function buyPending(error: unknown): boolean {
  return (error as Reply)?.response?.status === 503
}
