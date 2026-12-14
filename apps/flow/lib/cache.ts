type Key = readonly unknown[]

/** Default to memory only, including conversations, file imports and approval payloads. */
export function savedRead(ws: string, [path, params, ...extra]: Key) {
  if (
    !ws ||
    typeof path !== "string" ||
    !path.startsWith(`/workspace/${ws}/`) ||
    extra.length
  )
    return false
  const endpoint = path.slice(`/workspace/${ws}/`.length)
  if (endpoint === "workflows/runs")
    return (
      !!params &&
      typeof params === "object" &&
      Object.keys(params).length === 2 &&
      "status" in params &&
      params.status === "waiting_approval,waiting_handoff" &&
      "page_size" in params &&
      params.page_size === "1"
    )
  if (["sales-summary", "sales/daily", "sales/compare"].includes(endpoint))
    return (
      params === undefined ||
      (params !== null &&
        typeof params === "object" &&
        !Array.isArray(params) &&
        Object.entries(params).every(
          ([key, value]) =>
            ["from", "to", "compare_from", "compare_to"].includes(key) &&
            typeof value === "string" &&
            /^\d{4}-\d{2}-\d{2}(?:T\d{2}:\d{2}:\d{2}\.\d{3}Z)?$/.test(value)
        ))
    )
  return (
    params === undefined &&
    [
      "attention",
      "attention/priorities",
      "flow/scenes",
      "storefront/pages/home",
    ].includes(endpoint)
  )
}

export function visibleRead(
  route: string,
  ws: string,
  key: Key,
  observers: number
) {
  const path = key[0]
  if (typeof path !== "string" || !ws || !path.startsWith(`/workspace/${ws}/`))
    return false
  const endpoint = path.slice(`/workspace/${ws}/`.length)
  if (endpoint === "flow/scenes" && observers < 2) return false // Voice alone.
  // One observer belongs to the persistent bell on every screen.
  if (endpoint === "attention/priorities")
    return (
      observers > 1 &&
      ["/", "/dashboard", "/scenes/noticed", "/scenes/pulse"].includes(route)
    )
  if (route === "/workflows")
    return [
      "review-cases",
      "approvals/requests",
      "workflows/runs",
      "workflows/incidents",
    ].includes(endpoint)
  if (route === "/storefront")
    return endpoint.startsWith("storefront/pages/home")
  if (route.startsWith("/scenes/"))
    return (
      endpoint === "scheduled-reports" ||
      endpoint === "orders" ||
      savedRead(ws, key)
    )
  return (route === "/" || route === "/dashboard") && savedRead(ws, key)
}
