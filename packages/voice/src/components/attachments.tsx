"use client"

import { useRef, useState, type RefObject } from "react"
import { useLocale, useTranslations } from "next-intl"
import { FileSpreadsheet, FileText, Trash2 } from "lucide-react"
import { Button } from "@sayla/ui/components/button"
import { Notice } from "@sayla/ui/components/notice"
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogFooter,
} from "@sayla/ui/components/dialog"
import { referenceSize, sheetMime, type TranscriptRow } from "../lib/helpers"
import { useVoice, type Attachment } from "./provider"

/** The chosen reference files: thumbnail (opens the preview), name, size, state, retry and remove. */
export function AttachmentList({
  onPreview,
}: {
  onPreview: (file: Attachment, opener: HTMLElement) => void
}) {
  const t = useTranslations("voice")
  const locale = useLocale()
  const voice = useVoice()
  const pending = voice.attachments.filter((file) => file.state !== "submitted")
  if (!pending.length) return null
  // Narrow or short screens get one sideways row of chips, so ten files never push the
  // composer off a phone (P4-2); roomy screens (at least 40rem each way) keep the grid.
  return (
    <ul
      aria-label={t("attachments")}
      className="flex min-w-0 gap-2 overflow-x-auto overscroll-x-contain [@media(min-width:40rem)_and_(min-height:40rem)]:grid [@media(min-width:40rem)_and_(min-height:40rem)]:grid-cols-2 [@media(min-width:40rem)_and_(min-height:40rem)]:overflow-visible"
    >
      {pending.map((file) => (
        <li
          key={file.key}
          className="flex w-64 min-w-0 shrink-0 gap-3 py-1 [@media(min-width:40rem)_and_(min-height:40rem)]:w-auto [@media(min-width:40rem)_and_(min-height:40rem)]:py-2"
        >
          <Button
            className="size-11 min-h-11 min-w-11 shrink-0 p-0 [@media(min-width:40rem)_and_(min-height:40rem)]:size-14"
            variant="ghost"
            type="button"
            aria-label={t("previewReference", {
              number: file.ordinal,
            })}
            onClick={(event) => onPreview(file, event.currentTarget)}
          >
            {file.preview && file.file.type.startsWith("image/") ? (
              <img
                src={file.preview}
                alt={t("preview", { number: file.ordinal })}
                className="size-11 shrink-0 rounded-xl bg-foreground/5 object-contain [@media(min-width:40rem)_and_(min-height:40rem)]:size-14"
              />
            ) : sheetMime(file.file) ? (
              <FileSpreadsheet aria-hidden className="size-10 shrink-0" />
            ) : (
              <FileText aria-hidden className="size-10 shrink-0" />
            )}
          </Button>
          <div className="min-w-0 flex-1">
            <p className="truncate text-sm" title={file.name}>
              {file.ordinal}. {file.name}
            </p>
            {/* One line in a chip, two in the grid. */}
            <div className="flex gap-2 text-xs text-muted-foreground [@media(min-width:40rem)_and_(min-height:40rem)]:block">
              <p>{referenceSize(file.file.size, locale)}</p>
              <p role="status">{t(`fileStates.${file.state}`)}</p>
            </div>
            {file.error ? (
              <p role="alert" className="text-xs text-destructive">
                {file.error}
              </p>
            ) : null}
            {file.state === "failed" ? (
              <Button
                className="mt-1 min-h-11"
                type="button"
                variant="outline"
                disabled={voice.busy}
                aria-label={t("retryReference", {
                  number: file.ordinal,
                })}
                onClick={() => void voice.retryAttachment(file.key)}
              >
                {t("retry")}
              </Button>
            ) : null}
          </div>
          <Button
            className="min-h-11 min-w-11"
            size="icon"
            type="button"
            variant="ghost"
            disabled={voice.busy}
            aria-label={t("removeReference", {
              name: file.name,
              number: file.ordinal,
            })}
            onClick={(event) => {
              // Move focus before this button leaves the DOM: the dialog would otherwise
              // pull it onto its popup a frame later, away from the tray.
              const row = event.currentTarget.closest("li")
              ;(row?.nextElementSibling ?? row?.previousElementSibling)
                ?.querySelector("button")
                ?.focus()
              void voice.remove(file.key)
            }}
          >
            <Trash2 aria-hidden />
          </Button>
        </li>
      ))}
    </ul>
  )
}

/** Only stable keys and display names travel with the live message. */
export function SentAttachments({
  files,
}: {
  files: NonNullable<TranscriptRow["attachments"]>
}) {
  const { attachments } = useVoice()
  const locale = useLocale()
  const [previewKey, setPreviewKey] = useState<string | null>(null)
  const opener = useRef<HTMLButtonElement>(null)
  const grouped = files.length > 1
  return (
    <>
      <ul
        className={`my-1 grid max-w-full min-w-0 gap-2 ${grouped ? "w-[28rem] grid-cols-2" : "w-72 grid-cols-1"}`}
      >
        {files.map(({ key, name }) => {
          const file = attachments.find((item) => item.key === key)
          if (!file)
            return (
              <li key={key} className="break-all">
                {name}
              </li>
            )
          const Icon = sheetMime(file.file) ? FileSpreadsheet : FileText
          return (
            <li key={key} className="min-w-0">
              <button
                type="button"
                aria-haspopup="dialog"
                aria-label={name}
                className="flex min-h-11 w-full flex-col gap-1 rounded-xl border border-black/15 bg-white/25 p-2 text-left hover:bg-white/40 focus-visible:outline-2"
                onClick={(event) => {
                  opener.current = event.currentTarget
                  setPreviewKey(key)
                }}
              >
                {file.preview && file.file.type.startsWith("image/") ? (
                  <img
                    src={file.preview}
                    alt={name}
                    className={`w-full rounded-lg bg-black/5 object-contain ${grouped ? "aspect-square max-h-40" : "h-40"}`}
                  />
                ) : null}
                <span
                  className={`flex w-full items-center text-xs ${grouped ? "flex-wrap gap-1" : "gap-2"}`}
                >
                  {!file.file.type.startsWith("image/") ? (
                    <Icon aria-hidden className="size-5 shrink-0" />
                  ) : null}
                  <span
                    className="min-w-0 flex-1 truncate font-medium"
                    title={name}
                  >
                    {name}
                  </span>
                  <span
                    className={
                      grouped ? "w-full opacity-75" : "shrink-0 opacity-75"
                    }
                  >
                    {referenceSize(file.file.size, locale)}
                  </span>
                </span>
              </button>
            </li>
          )
        })}
      </ul>
      <AttachmentPreview
        previewKey={previewKey}
        onClose={() => setPreviewKey(null)}
        finalFocus={opener}
      />
    </>
  )
}

/** One reference file in a dialog: the image, a PDF link, or why there is no preview. */
export function AttachmentPreview({
  previewKey,
  onClose,
  finalFocus,
}: {
  previewKey: string | null
  onClose: () => void
  finalFocus: RefObject<HTMLElement | null>
}) {
  const t = useTranslations("voice")
  const locale = useLocale()
  const voice = useVoice()
  const preview = voice.attachments.find((file) => file.key === previewKey)
  const [unavailable, setUnavailable] = useState<string | null>(null)
  const previewUnavailable = unavailable === previewKey
  return (
    <Dialog
      open={Boolean(preview)}
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <DialogContent showCloseButton={false} finalFocus={finalFocus}>
        <DialogHeader>
          <DialogTitle className="break-words">{preview?.name}</DialogTitle>
        </DialogHeader>
        {preview ? (
          <p className="text-sm text-muted-foreground">
            {referenceSize(preview.file.size, locale)} · {preview.file.type}
          </p>
        ) : null}
        {preview?.file.type.startsWith("image/") && !previewUnavailable ? (
          <img
            src={preview.preview}
            alt={preview.name}
            className="max-h-[60dvh] w-full rounded-xl object-contain"
            onError={() => setUnavailable(previewKey)}
          />
        ) : preview && sheetMime(preview.file) ? (
          <Notice variant="info" title={t("sheetNoPreview")} />
        ) : preview?.file.type === "application/pdf" ? (
          <>
            <p className="text-sm text-muted-foreground">
              {t("pdfPreviewHint")}
            </p>
            <a
              className="inline-flex min-h-11 items-center text-sm font-medium underline underline-offset-4"
              href={preview.preview}
              target="_blank"
              rel="noopener noreferrer"
            >
              {t("openPdf")}
            </a>
          </>
        ) : (
          <Notice variant="error" title={t("previewUnavailable")} />
        )}
        <DialogFooter>
          <Button className="min-h-11" onClick={onClose}>
            {t("closePreview")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
