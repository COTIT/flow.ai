"use client"

import { type ReactNode } from "react"
import Markdown from "react-markdown"
import remarkGfm from "remark-gfm"
import { useLocale, useTranslations } from "next-intl"
import { Check, CheckCheck, ExternalLink } from "lucide-react"
import { SAFE_HREF, type TranscriptRow } from "../lib/helpers"
import { useVoice } from "./provider"
import { SentAttachments } from "./attachments"
import { VoiceResult } from "./results/index"
import { ResultSelection } from "./conversation-results"

// Tiptap serializes underline as <u>. Recognize only that exact pair, leaving raw HTML inert.
type Node = {
  type: string
  value?: string
  children?: Node[]
  data?: { hName: string }
}
function underline() {
  return function visit(node: Node) {
    const children = node.children
    if (!children) return
    let start = -1
    for (let i = 0; i < children.length; i++) {
      const child = children[i]!
      visit(child)
      if (child.type !== "html") continue
      if (child.value === "<u>") start = i
      if (child.value === "</u>" && start >= 0) {
        children.splice(start, i - start + 1, {
          type: "emphasis",
          data: { hName: "u" },
          children: children.slice(start + 1, i),
        })
        i = start
        start = -1
      }
    }
  }
}

/**
 * The conversation lines: user and agent bubbles, action notes, record links and result cards.
 * Agent-text links go through the host's resolveHref; one it refuses ("") stays plain text.
 */
export function TranscriptRows({
  rows,
  renderResult,
}: {
  rows: TranscriptRow[]
  /** Draws a result row in place of the shared card (a host that shows results elsewhere). */
  renderResult?: (row: TranscriptRow) => ReactNode
}) {
  const t = useTranslations("voice")
  const locale = useLocale()
  const { resolveHref, historyEnabled } = useVoice()
  return rows.map((row) =>
    // voice-rich-results: server-built picture for a read result.
    row.role === "result" && row.views ? (
      <div key={row.id} className="flex w-full min-w-0 flex-col gap-1">
        {renderResult ? renderResult(row) : <VoiceResult views={row.views} />}
        <ResultSelection row={row} />
      </div>
    ) : row.role === "link" && row.href ? (
      <a
        key={row.id}
        data-role="link"
        href={row.href}
        target={row.href.startsWith("mailto:") ? undefined : "_blank"}
        rel="noopener noreferrer"
        aria-label={
          row.href.startsWith("mailto:")
            ? undefined
            : t("openRecordNamed", { name: row.text })
        }
        className="inline-flex min-h-11 max-w-[80%] items-center gap-2 self-start rounded-2xl rounded-bl-md border border-(--gold) px-4 py-2 text-sm font-medium break-all text-foreground underline-offset-4 transition-transform duration-100 hover:underline focus-visible:ring-2 focus-visible:ring-(--gold) focus-visible:outline-none active:scale-[0.97] motion-reduce:transition-none"
      >
        {row.text}
        {row.href.startsWith("mailto:") ? null : (
          <span
            aria-hidden
            className="inline-flex shrink-0 items-center gap-1 text-xs text-muted-foreground"
          >
            {t("newTab")} <ExternalLink className="size-4" />
          </span>
        )}
      </a>
    ) : (
      <div
        key={row.id}
        data-role={row.role}
        data-delivery={row.delivery}
        data-historical={row.historical || undefined}
        className={
          row.role === "action"
            ? "max-w-[65ch] self-center rounded-full border border-(--hair) px-3 py-1 text-center text-xs text-muted-foreground"
            : row.role === "user"
              ? "max-w-[80%] self-end rounded-2xl rounded-br-md bg-(--gold) px-4 py-2 text-sm leading-relaxed break-words whitespace-pre-wrap text-black"
              : "max-w-[80%] self-start rounded-2xl rounded-bl-md border border-(--hair) bg-card px-4 py-2 text-sm leading-relaxed break-words whitespace-pre-wrap"
        }
      >
        <span className="sr-only">{t(`roles.${row.role}`)}: </span>
        {row.role === "agent" ? (
          <div className="min-w-0 space-y-2 [overflow-wrap:anywhere] whitespace-normal [&_blockquote]:border-l-2 [&_blockquote]:pl-3 [&_code]:rounded [&_code]:bg-foreground/10 [&_code]:px-1 [&_li+li]:mt-1 [&_ol]:list-decimal [&_ol]:pl-5 [&_p]:whitespace-pre-wrap [&_pre]:overflow-x-auto [&_pre]:p-2 [&_td]:border-b [&_td]:p-2 [&_th]:border-b [&_th]:p-2 [&_ul]:list-disc [&_ul]:pl-5">
            {row.text.length > 32768 ? (
              <p>{row.text}</p>
            ) : (
              <Markdown
                remarkPlugins={[remarkGfm]}
                skipHtml
                allowedElements={[
                  "p",
                  "br",
                  "strong",
                  "em",
                  "del",
                  "pre",
                  "code",
                  "blockquote",
                  "ol",
                  "ul",
                  "li",
                  "a",
                  "h1",
                  "h2",
                  "h3",
                  "h4",
                  "h5",
                  "h6",
                  "table",
                  "thead",
                  "tbody",
                  "tr",
                  "th",
                  "td",
                ]}
                components={{
                  h1: ({ children }) => (
                    <h3 className="text-base font-semibold">{children}</h3>
                  ),
                  h2: ({ children }) => (
                    <h3 className="text-base font-semibold">{children}</h3>
                  ),
                  h3: ({ children }) => (
                    <h4 className="font-semibold">{children}</h4>
                  ),
                  table: ({ children }) => (
                    <div className="max-w-full overflow-x-auto" tabIndex={0}>
                      <table className="w-full text-start whitespace-nowrap">
                        {children}
                      </table>
                    </div>
                  ),
                  a: ({ href, children }) => {
                    const target =
                      href &&
                      (SAFE_HREF.test(href) ||
                        (historyEnabled &&
                          /^\/(accounting|purchases|purchase-returns|sales-returns|supplier-bills|supplier-payments|customers|finance|reports|imports|search|payments)(\/|$)/.test(
                            href
                          )))
                        ? resolveHref(href)
                        : ""
                    return target ? (
                      <a
                        href={target}
                        target="_blank"
                        rel="noopener noreferrer"
                        className="font-medium underline underline-offset-4"
                      >
                        {children}{" "}
                        <span className="text-xs">({t("newTab")})</span>
                      </a>
                    ) : (
                      <>{children}</>
                    )
                  },
                }}
              >
                {row.text}
              </Markdown>
            )}
          </div>
        ) : row.role === "user" && historyEnabled ? (
          <div className="whitespace-normal [&_a]:underline [&_blockquote]:border-l-2 [&_blockquote]:pl-2 [&_code]:rounded [&_code]:bg-black/10 [&_ol]:list-decimal [&_ol]:pl-5 [&_p]:whitespace-pre-wrap [&_pre]:overflow-auto [&_ul]:list-disc [&_ul]:pl-5">
            <Markdown
              remarkPlugins={[remarkGfm, underline]}
              allowedElements={[
                "p",
                "br",
                "strong",
                "em",
                "del",
                "u",
                "pre",
                "code",
                "blockquote",
                "ol",
                "ul",
                "li",
                "a",
              ]}
              unwrapDisallowed
              components={{
                a: ({ href, children }) =>
                  href && /^https?:\/\//i.test(href) ? (
                    <a href={href} target="_blank" rel="noopener noreferrer">
                      {children}
                    </a>
                  ) : (
                    <>{children}</>
                  ),
              }}
            >
              {row.text}
            </Markdown>
          </div>
        ) : (
          row.text
        )}
        {row.role === "user" && row.attachments?.length ? (
          <SentAttachments files={row.attachments} />
        ) : null}
        {historyEnabled && row.delivery ? (
          <span
            className="mt-1 flex items-center gap-1 text-xs opacity-75"
            role="status"
          >
            {row.createdAt && Number.isFinite(Date.parse(row.createdAt)) ? (
              <time
                dateTime={row.createdAt}
                title={new Date(row.createdAt).toLocaleString(locale)}
              >
                {new Date(row.createdAt).toLocaleTimeString(locale, {
                  hour: "numeric",
                  minute: "2-digit",
                })}
              </time>
            ) : null}
            {row.delivery === "read" ? (
              <CheckCheck className="size-4" aria-hidden />
            ) : row.delivery === "sent_unconfirmed" ? (
              <Check className="size-4" aria-hidden />
            ) : null}
            {t(`delivery.${row.delivery}`)}
          </span>
        ) : null}
      </div>
    )
  )
}
