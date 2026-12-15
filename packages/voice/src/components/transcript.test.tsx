import { renderToStaticMarkup } from "react-dom/server"
import { describe, expect, it, vi } from "vitest"

import type { TranscriptRow } from "../lib/helpers"
import { VoiceContext } from "./provider"
import { stubVoice } from "./stub-voice"
import { TranscriptRows } from "./transcript"

vi.mock("next-intl", () => ({
  useTranslations: () =>
    Object.assign((key: string) => key, { has: () => false }),
  useLocale: () => "en",
}))

const html = (
  rows: TranscriptRow[],
  options: {
    historyEnabled?: boolean
    resolveHref?: (href: string) => string
    renderResult?: (row: TranscriptRow) => React.ReactNode
  } = {}
) =>
  renderToStaticMarkup(
    <VoiceContext.Provider
      value={stubVoice({
        historyEnabled: options.historyEnabled,
        ...(options.resolveHref ? { resolveHref: options.resolveHref } : {}),
      })}
    >
      <TranscriptRows rows={rows} renderResult={options.renderResult} />
    </VoiceContext.Provider>
  )

describe("TranscriptRows", () => {
  it("draws user, agent and action lines with their role for screen readers", () => {
    const out = html([
      { id: "1", role: "user", text: "Show orders" },
      { id: "2", role: "agent", text: "Here they are" },
      { id: "3", role: "action", text: "Looked up orders" },
    ])
    expect(out).toContain('data-role="user"')
    expect(out).toContain('data-role="agent"')
    expect(out).toContain('data-role="action"')
    expect(out).toContain("roles.user")
    expect(out).toContain("Here they are")
  })

  it("distinguishes queued from sent-but-unconfirmed archived text", () => {
    const out = html(
      [
        {
          id: "1",
          role: "user",
          text: "first",
          delivery: "queued",
          historical: true,
        },
        {
          id: "2",
          role: "user",
          text: "second",
          delivery: "sent_unconfirmed",
          historical: true,
        },
      ],
      { historyEnabled: true }
    )
    expect(out).toContain("delivery.queued")
    expect(out).toContain("delivery.sent_unconfirmed")
    expect(out).toContain('data-historical="true"')
    expect(out).not.toContain("completed")
  })

  it("shows local send time, read state and safe user Markdown", () => {
    const out = html(
      [
        {
          id: "1",
          role: "user",
          text: "**Sales** <u>today</u> [unsafe](javascript:alert) ![x](https://tracker.test/p.png) <script>alert(1)</script>",
          delivery: "read",
          createdAt: "2026-12-12T12:30:00Z",
        },
      ],
      { historyEnabled: true }
    )
    expect(out).toContain("<strong>Sales</strong>")
    expect(out).toContain("<u>today</u>")
    expect(out).not.toContain("javascript:")
    expect(out).toContain("<time")
    expect(out).toContain("delivery.read")
    expect(out).not.toMatch(/<img|<script/)
  })

  it("opens a record link row in a new tab without opener or referrer", () => {
    const out = html([
      {
        id: "1",
        role: "link",
        text: "Order 7",
        href: "https://office.test/orders/7",
      },
    ])
    expect(out).toContain('href="https://office.test/orders/7"')
    expect(out).toContain('target="_blank"')
    expect(out).toContain('rel="noopener noreferrer"')
  })

  it("keeps agent-text links as Office had them by default", () => {
    const out = html([
      {
        id: "1",
        role: "agent",
        text: "See [the order](/orders/7) or [docs](https://docs.test)",
      },
    ])
    expect(out).toContain('href="/orders/7"')
    expect(out).toContain('href="https://docs.test"')
  })

  it("passes agent-text links through the host's resolveHref; a refused one stays text", () => {
    const out = html(
      [
        {
          id: "1",
          role: "agent",
          text: "See [the order](/orders/7) or [docs](https://evil.test)",
        },
      ],
      {
        resolveHref: (href) =>
          href.startsWith("/orders/") ? `https://office.test${href}` : "",
      }
    )
    expect(out).toContain('href="https://office.test/orders/7"')
    expect(out).not.toContain("evil.test")
    expect(out).toContain("docs")
  })

  it("draws a result row with the shared result card unless the host draws it", () => {
    const row: TranscriptRow = {
      id: "r",
      role: "result",
      text: "",
      views: [{ kind: "trail", events: [] }],
    }
    expect(html([row])).toContain('data-role="result"')
    expect(
      html([row], { renderResult: () => <button>View result</button> })
    ).toContain("View result")
  })
})

it("warns before opening page links and leaves email to the user's mail app", () => {
  const page = html([
    { id: "1", role: "link", text: "Orders", href: "/orders" },
  ])
  expect(page).toContain("newTab")
  const email = html([
    {
      id: "2",
      role: "link",
      text: "Support",
      href: "mailto:help@example.test",
    },
  ])
  expect(email).toContain('href="mailto:help@example.test"')
  expect(email).not.toMatch(/target=|openRecordNamed|newTab/)
})

it.each([true, false])(
  "renders safe assistant Markdown (historical %s)",
  (historical) => {
    const out = html(
      [
        {
          id: "a",
          role: "agent",
          historical,
          text: "## Results\n\n**Total**\n\n|Item|Price|\n|---|---|\n|Milk|10|\n\n[orders](/orders) [fake](javascript:alert) ![tracking](https://tracker.test) <button>Approve</button>",
        },
      ],
      { resolveHref: (path) => (path === "/orders" ? "/orders" : "") }
    )
    expect(out).toContain("<strong>Total</strong>")
    expect(out).toContain("<table")
    expect(out).toContain('href="/orders"')
    expect(out).not.toMatch(/<button|<img|javascript:|tracker.test/)
  }
)

it("keeps model-supplied secure forms and unreviewed internal links inert", () => {
  const out = html(
    [
      {
        id: "a",
        role: "agent",
        text: "[secure](/voice/secure?operation=delete) [other](/api/action) [purchase](/purchases)",
      },
    ],
    { historyEnabled: true, resolveHref: (path) => path }
  )
  expect(out).not.toContain('href="/voice')
  expect(out).not.toContain('href="/api')
  expect(out).toContain('href="/purchases"')
})
