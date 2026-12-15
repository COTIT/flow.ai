"use client"

import { useEffect, useId, useLayoutEffect, useState, type RefObject } from "react"
import { Button } from "@sayla/ui/components/button"
import { Input } from "@sayla/ui/components/input"
import { Dialog, DialogContent, DialogTitle } from "@sayla/ui/components/dialog"
import { useTranslations } from "next-intl"
import { EditorContent, useEditor } from "@tiptap/react"
import StarterKit from "@tiptap/starter-kit"
import { Markdown } from "@tiptap/markdown"
import {
  Bold,
  Code,
  FileCode,
  Italic,
  Link2,
  List,
  ListOrdered,
  Quote,
  Strikethrough,
  Underline,
} from "lucide-react"

export function PromptEditor({
  inline,
  fieldRef,
  draft,
  change,
}: {
  inline: boolean
  fieldRef: RefObject<HTMLElement | null>
  draft: string
  change: (text: string) => void
}) {
  const t = useTranslations("shell.format")
  const labels = useTranslations()
  const toolsId = useId()
  const [expanded, setExpanded] = useState(false)
  const editor = useEditor({
    immediatelyRender: false,
    shouldRerenderOnTransaction: true,
    extensions: [
      StarterKit.configure({
        link: { openOnClick: false, autolink: false, linkOnPaste: false },
        horizontalRule: false,
        heading: false,
      }),
      Markdown,
    ],
    editorProps: {
      attributes: {
        role: "textbox",
        "aria-multiline": "true",
        "aria-label": labels("voice.message"),
        "aria-placeholder": labels("shell.placeholder"),
        "data-flow-composer": "",
        "data-flow-pane": "composer",
        class:
          "max-h-[clamp(2.75rem,calc(var(--flow-vh,100dvh)*0.45-9rem),8rem)] [@media(max-height:500px)]:max-h-11 min-h-11 overflow-y-auto px-3 py-2.5 text-base outline-none sm:text-sm [&_a]:underline [&_blockquote]:border-l-2 [&_blockquote]:pl-2 [&_code]:rounded [&_code]:bg-foreground/10 [&_li_p]:whitespace-pre-wrap [&_ol]:list-decimal [&_ol]:pl-5 [&_pre]:whitespace-pre-wrap [&_ul]:list-disc [&_ul]:pl-5",
      },
      handleKeyDown(view, event) {
        if (
          event.key !== "Enter" ||
          event.shiftKey ||
          event.isComposing ||
          view.composing ||
          event.keyCode === 229
        )
          return false
        event.preventDefault()
        view.dom.closest("form")?.requestSubmit()
        return true
      },
    },
    onUpdate: ({ editor }) =>
      change(editor.isEmpty ? "" : editor.getMarkdown()),
  })
  useLayoutEffect(() => {
    if (!editor) return
    fieldRef.current = editor.view.dom
    return () => {
      fieldRef.current = null
    }
  }, [editor, fieldRef])
  useEffect(() => {
    if (!editor || editor.getMarkdown() === draft) return
    // Suggestions, restored drafts and a successful send originate outside the editor.
    editor.commands.setContent(draft, {
      contentType: "markdown",
      emitUpdate: false,
    })
  }, [draft, editor])

  const [link, setLink] = useState<string | null>(null)
  if (!editor) return null
  const chain = () => editor.chain().focus()
  const href = link?.trim() ?? ""
  const invalid = Boolean(
    href && (!/^https?:\/\//i.test(href) || !URL.canParse(href))
  )
  function applyLink() {
    if (!editor || invalid) return
    const command = chain().extendMarkRange("link")
    if (!href) command.unsetLink().run()
    else if (editor.state.selection.empty && !editor.isActive("link"))
      command
        .insertContent({
          type: "text",
          text: href,
          marks: [{ type: "link", attrs: { href } }],
        })
        .run()
    else command.setLink({ href }).run()
    setLink(null)
  }
  const actions = [
    ["bold", Bold, () => chain().toggleBold().run()],
    ["italic", Italic, () => chain().toggleItalic().run()],
    ["underline", Underline, () => chain().toggleUnderline().run()],
    ["strike", Strikethrough, () => chain().toggleStrike().run()],
    ["link", Link2, () => setLink(editor.getAttributes("link").href ?? "")],
    ["orderedList", ListOrdered, () => chain().toggleOrderedList().run()],
    ["bulletList", List, () => chain().toggleBulletList().run()],
    ["blockquote", Quote, () => chain().toggleBlockquote().run()],
    ["code", Code, () => chain().toggleCode().run()],
    ["codeBlock", FileCode, () => chain().toggleCodeBlock().run()],
  ] as const

  return (
    <>
      <Dialog
        open={link !== null}
        onOpenChange={(open) => {
          if (!open) setLink(null)
        }}
      >
        <DialogContent finalFocus={fieldRef}>
          <DialogTitle>{t("link")}</DialogTitle>
          <label>
            {t("url")}
            <Input
              type="url"
              placeholder="https://"
              value={link ?? ""}
              aria-invalid={invalid}
              onChange={(event) => setLink(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                  event.preventDefault()
                  applyLink()
                }
              }}
            />
          </label>
          {invalid ? <p role="alert">{t("invalid")}</p> : null}
          <Button type="button" disabled={invalid} onClick={applyLink}>
            {t("apply")}
          </Button>
        </DialogContent>
      </Dialog>
      <button
        type="button"
        aria-label={t("toggle")}
        aria-expanded={expanded}
        aria-controls={expanded ? toolsId : undefined}
        onMouseDown={(event) => event.preventDefault()}
        onClick={() => setExpanded(!expanded)}
        className={`size-11 shrink-0 rounded-lg font-medium text-muted-foreground underline hover:bg-accent focus-visible:-outline-offset-2 ${inline ? "" : "absolute bottom-1 left-14"}`}
      >
        Aa
      </button>
      {expanded ? (
        <div
          id={toolsId}
          role="group"
          aria-label={t("toggle")}
          data-format-popover={inline || undefined}
          className={`flex min-w-0 overflow-x-auto text-muted-foreground ${inline ? "absolute inset-x-0 top-0 z-10 rounded-lg bg-card shadow-lg" : ""}`}
        >
          {actions.map(([name, Icon, run]) => (
            <button
              key={name}
              type="button"
              title={t(name)}
              aria-label={t(name)}
              aria-pressed={editor.isActive(name)}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => run()}
              className="grid size-11 shrink-0 place-items-center rounded-lg hover:bg-accent focus-visible:-outline-offset-2 aria-pressed:bg-accent aria-pressed:text-foreground"
            >
              <Icon aria-hidden className="size-4" />
            </button>
          ))}
        </div>
      ) : null}
      <div className={`relative min-w-0 ${inline ? "flex-1" : ""}`}>
        {!draft ? (
          <span
            className="pointer-events-none absolute inset-x-3 top-2.5 truncate text-base text-muted-foreground sm:text-sm"
            aria-hidden
          >
            {labels("shell.placeholder")}
          </span>
        ) : null}
        <EditorContent editor={editor} />
      </div>
    </>
  )
}
