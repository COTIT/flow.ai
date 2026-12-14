import { createHash } from "node:crypto"

/** Only the app's matching cookie crosses into server-side API calls. Never forward the Cookie header. */
export function serverAuthorization(
  request: Request,
  client: "flow" | "office"
) {
  const auth = request.headers.get("authorization") ?? ""
  if (!auth.startsWith("Bearer browser.")) return auth
  for (const pair of (request.headers.get("cookie") ?? "").split(";")) {
    const [name, plain] = pair.trim().split("=")
    if (
      name !== "__Host-sayla-" + client ||
      !plain ||
      !/^[a-f0-9]{64}$/.test(plain)
    )
      continue
    const hash = createHash("sha256")
      .update("sayla:" + client + ":" + plain)
      .digest("hex")
    if (auth === "Bearer browser." + client + "." + hash)
      return "Bearer " + plain
  }
  return ""
}
