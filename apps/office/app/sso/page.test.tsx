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
