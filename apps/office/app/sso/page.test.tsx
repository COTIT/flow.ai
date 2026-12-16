import { renderToStaticMarkup } from "react-dom/server"
import { expect, test, vi } from "vitest"
import SignInBridge from "./page"

vi.mock("@/components/states", () => ({ NoAccess: () => <p>Access denied</p> }))
vi.mock("next-intl", () => ({ useTranslations: () => (key: string) => key }))
vi.mock("@sayla/api-client/auth", () => ({
  useSession: (select: (s: object) => unknown) =>
    select({ token: "browser.office.example", hydrated: true, workspaceId: null }),
}))

test("does not render a denial before the bridge has determined the requesting client", () => {
  const html = renderToStaticMarkup(<SignInBridge />)
  expect(html).toContain('role="status"')
  expect(html).not.toContain("Access denied")
})

test.each(["field", "till", "flow"])("missing workspace for %s respects the requesting client", (client) => {
  const location = {
    origin: "https://office.genesy.app",
    search: `?client=${client}&state=${"a".repeat(64)}&challenge=${"b".repeat(43)}`,
  }
  vi.stubGlobal("window", { location })
  vi.stubGlobal("location", location)
  try {
    const html = renderToStaticMarkup(<SignInBridge />)
    if (client === "flow") expect(html).toContain("Access denied")
    else expect(html).toContain('role="status"')
  } finally {
    vi.unstubAllGlobals()
  }
})
