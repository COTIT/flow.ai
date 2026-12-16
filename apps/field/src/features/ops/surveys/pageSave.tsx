import { createContext, useCallback, useContext, useEffect, useRef, useState, type RefObject } from 'react'

/**
 * One Save for a draft survey's page (QA #25): the survey's fields and every
 * question card register here, and the page's single button saves whatever
 * changed, one form at a time. Each form still shows
 * the API's refusal under its own fields.
 */
type Save = () => Promise<unknown>

interface PageSave {
  /** A form reports whether it holds unsaved edits, and how to save them. */
  report: (key: string, dirty: boolean, save: Save) => void
  forget: (key: string) => void
}

// Pin the revision the editor opened. Only confirmed local writes advance it.
// An unrelated refetch must never upgrade a stale edit to a newer revision.
export const SurveyRevisionContext = createContext<RefObject<number> | null>(null)

export const PageSaveContext = createContext<PageSave | null>(null)

export function usePageSaveRoot() {
  const saves = useRef(new Map<string, Save>())
  const [dirty, setDirty] = useState<ReadonlySet<string>>(new Set())
  const [saving, setSaving] = useState(false)
  const [saved, setSaved] = useState(false)

  const [value] = useState<PageSave>(() => ({
    report: (key, isDirty, save) => {
      saves.current.set(key, save)
      setDirty((d) => (d.has(key) === isDirty ? d : toggled(d, key, isDirty)))
      if (isDirty) setSaved(false)
    },
    forget: (key) => {
      saves.current.delete(key)
      setDirty((d) => (d.has(key) ? toggled(d, key, false) : d))
    },
  }))

  const saveAll = useCallback(async () => {
    setSaving(true)
    let ok = true
    for (const [key, save] of [...saves.current]) {
      if (!dirty.has(key)) continue
      try {
        await save()
      } catch {
        // A revision conflict invalidates all following writes in this batch.
        ok = false
        break
      }
    }
    setSaving(false)
    setSaved(ok)
  }, [dirty])

  return { context: value, unsaved: dirty.size > 0, saving, saved, saveAll }
}

function toggled(set: ReadonlySet<string>, key: string, on: boolean) {
  const next = new Set(set)
  if (on) next.add(key)
  else next.delete(key)
  return next
}

/** Register a form with the page's Save. Outside a page root it does nothing. */
export function usePageSave(key: string, dirty: boolean, save: Save) {
  const page = useContext(PageSaveContext)
  // Every render: the save closes over the form's latest values.
  useEffect(() => {
    page?.report(key, dirty, save)
  })
  useEffect(() => () => page?.forget(key), [page, key])
}
