// Local-only review canvas for the seeded stack. Production CSP stays unchanged.
import console from "node:console"
import { readFileSync } from "node:fs"
import { createServer, request } from "node:http"
import { PORTS, readState, alive } from "./stack.mjs"

const host = "127.0.0.1"
const state = readState()
if (!state || !["office", "till", "api"].every((app) => alive(state.pids[app])))
  throw new Error("Start the local demo with stack:up first")

const root = PORTS.shop + 10
const origin = (port) => `http://${host}:${port}`
const canvas = origin(root)
const html = readFileSync(new URL("./canvas.html", import.meta.url), "utf8")
  .replaceAll("{{office}}", origin(root + 1))
  .replaceAll("{{till}}", origin(root + 2))

function listen(port, handle) {
  createServer((req, res) => {
    if (
      req.headers.host !== `${host}:${port}` ||
      !req.url.startsWith("/") ||
      req.url.startsWith("//")
    ) {
      res.writeHead(400).end()
      return
    }
    handle(req, res)
  }).listen(port, host)
}

for (const [index, app] of ["office", "till"].entries()) {
  // Each app retains its own storage, API routes and service worker.
  listen(root + index + 1, (req, res) => {
    const upstream = request(
      {
        host,
        port: PORTS[app],
        path: req.url,
        method: req.method,
        headers: { ...req.headers, host: `${host}:${PORTS[app]}` },
      },
      (reply) => {
        const headers = reply.headers
        const csp = headers["content-security-policy"]
        if (csp)
          headers["content-security-policy"] = csp.replace(
            "frame-ancestors 'none'",
            `frame-ancestors ${canvas}`
          )
        res.writeHead(reply.statusCode, headers)
        reply.pipe(res)
      }
    )
    upstream.on("error", () => res.writeHead(502).end("Local app unavailable"))
    req.pipe(upstream)
  })
}

listen(root, (req, res) => {
  if (req.url !== "/") return res.writeHead(404).end()
  res
    .writeHead(200, {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "no-store",
      "Content-Security-Policy": `default-src 'none'; frame-ancestors 'none'; frame-src ${origin(root + 1)} ${origin(root + 2)}; style-src 'unsafe-inline'; script-src 'unsafe-inline'`,
    })
    .end(html)
})
console.log(`Sayla review canvas at ${canvas}`)
