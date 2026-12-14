/** Registered web clients only. A callback never comes from a request parameter.
 * Keep in sync with the API browser client origin checks. */
export type StaffApp = "office" | "field" | "flow" | "till"
type Client = Exclude<StaffApp, "office">
type Origins = Record<StaffApp | "shop" | "landing", string>
const deployments: Origins[] = [
  {
    office: "https://office.genesy.app",
    flow: "https://flow.genesy.app",
    field: "https://app.ruahaenergy.com",
    till: "https://till.genesy.app",
    shop: "https://shop.genesy.app",
    landing: "https://genesy.app",
  },
  {
    office: "https://staging-office.genesy.app",
    flow: "https://staging-flow.genesy.app",
    field: "https://staging-field.genesy.app",
    till: "https://staging-till.genesy.app",
    shop: "https://staging-shop.genesy.app",
    landing: "https://staging.genesy.app",
  },
  {
    office: "http://localhost:3001",
    flow: "http://localhost:3005",
    field: "http://localhost:3002",
    till: "http://localhost:3003",
    shop: "http://localhost:3000",
    landing: "http://localhost:3004",
  },
]

export function appOrigins(app: StaffApp, origin: string) {
  return deployments.find((d) => d[app] === origin)
}

export function browserEnabled(app: StaffApp) {
  return (
    typeof window !== "undefined" && !!appOrigins(app, window.location.origin)
  )
}

export function officeRequest() {
  return browserEnabled("office")
    ? { headers: { "X-Sayla-Browser": "1" } }
    : undefined
}

function random() {
  return Array.from(crypto.getRandomValues(new Uint8Array(32)), (b) =>
    b.toString(16).padStart(2, "0")
  ).join("")
}

export async function challenge(verifier: string) {
  const digest = await crypto.subtle.digest(
    "SHA-256",
    new TextEncoder().encode(verifier)
  )
  return btoa(String.fromCharCode(...new Uint8Array(digest)))
    .replaceAll("+", "-")
    .replaceAll("/", "_")
    .replace(/=+$/, "")
}

const storageKey = "sayla.authorization"
export async function startSignIn(client: Client, next = "/") {
  const apps = appOrigins(client, window.location.origin)
  if (!apps) return
  const verifier = random()
  const state = random()
  const params = new URLSearchParams({
    client,
    state,
    challenge: await challenge(verifier),
  })
  sessionStorage.setItem(
    storageKey,
    JSON.stringify({ client, state, verifier, next })
  )
  window.location.replace(apps.office + "/sso?" + params)
}

/** Office parses a closed set of clients, including on the unauthenticated path. */
export function authorizationRequest(origin: string, search: string) {
  const apps = appOrigins("office", origin)
  const params = new URLSearchParams(search)
  const client = params.get("client")
  const state = params.get("state") ?? ""
  const challenge = params.get("challenge") ?? ""
  if (
    !apps ||
    (client !== "flow" && client !== "field" && client !== "till") ||
    !/^[a-f0-9]{64}$/.test(state) ||
    !/^[A-Za-z0-9_-]{43}$/.test(challenge)
  )
    return null
  return {
    client,
    challenge,
    callback: (code?: string) =>
      apps[client] +
      "/login#" +
      new URLSearchParams({ state, ...(code ? { code } : { anonymous: "1" }) }),
  }
}

export async function takeSignIn(client: Client) {
  if (!browserEnabled(client) || window.location.pathname !== "/login")
    return null
  const params = new URLSearchParams(window.location.hash.slice(1))
  if (!params.has("state")) return null
  const raw = sessionStorage.getItem(storageKey)
  history.replaceState(
    history.state,
    "",
    window.location.pathname + window.location.search
  )
  sessionStorage.removeItem(storageKey)
  if (!raw) return "anonymous" as const
  const saved = JSON.parse(raw) as {
    client: string
    state: string
    verifier: string
    next: string
  }
  const code = params.get("code") ?? ""
  if (
    saved.client !== client ||
    saved.state !== params.get("state") ||
    !/^[a-f0-9]{64}$/.test(code)
  )
    return "anonymous" as const
  // Keep redirect data out of exchange bodies (particularly the POS device call).
  sessionStorage.setItem(storageKey + ".next", saved.next)
  return { code, verifier: saved.verifier }
}
export function takeReturnPath() {
  const value = sessionStorage.getItem(storageKey + ".next")
  sessionStorage.removeItem(storageKey + ".next")
  return value
}

/** Offline sessions retain only the app's existing, owner-scoped offline access. */
export async function browserSessionRevoked(token: string) {
  if (!token.startsWith("browser.")) return false
  try {
    const path = token.startsWith("browser.field.")
      ? "/v1/farm/me"
      : "/v1/me/workspaces"
    const response = await fetch(path, {
      headers: { Authorization: "Bearer " + token },
      cache: "no-store",
      redirect: "error",
      signal: AbortSignal.timeout(10000),
    })
    return response.status === 401
  } catch {
    return false
  }
}

export function watchBrowserSession(
  read: () => string | null,
  expired: () => void
) {
  const verify = async () => {
    const token = read()
    if (token && (await browserSessionRevoked(token)) && read() === token)
      expired()
  }
  window.addEventListener("focus", verify)
  window.addEventListener("online", verify)
  window.addEventListener("pageshow", verify)
  return () => {
    window.removeEventListener("focus", verify)
    window.removeEventListener("online", verify)
    window.removeEventListener("pageshow", verify)
  }
}
