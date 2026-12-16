import { useEffect, useRef, useState } from 'react'
import { useForm, useWatch, type DefaultValues, type Path, type PathValue, type Resolver } from 'react-hook-form'
import { z } from 'zod'
import { useSession } from '@/app/session'
import { indexedDbDraftStore, queueDraft, type DraftStore } from '@/lib/drafts'
import { newUuid } from '@/lib/ids'

// `version` is optional so drafts written before it existed still parse.
const envelope = z.object({
  clientRef: z.string().uuid(),
  values: z.record(z.string(), z.string()),
  version: z.string().nullish(),
  savedAt: z.number().optional(),
})

export interface PersistentFormOptions {
  /** Fields added after drafts already existed. Only these can be missing on restore. */
  optionalFields?: readonly string[]
  store?: DraftStore
  /**
   * The server record's version (e.g. its `captured_at`). A stored draft of a
   * different version is discarded on restore: the record changed since it
   * was typed, and an abandoned edit must not resurrect over newer data.
   */
  version?: string | null
}

type PersistentState = { restoredAt?: number | null; key: string; ready: boolean; dirty: boolean; storageError: boolean; clientRef: string; touched?: boolean }

const versioned = (version: string | null | undefined) => (version == null ? {} : { version })

/** Form-only persistence; never queues or replays a server mutation. */
export function usePersistentForm<T extends Record<string, string>>(
  name: string,
  scope: string,
  defaults: T,
  resolver?: Resolver<T>,
  options: DraftStore | PersistentFormOptions = {},
) {
  const { store = indexedDbDraftStore, version } = 'get' in options ? { store: options, version: undefined } : options
  const session = useSession()
  const owner = session.data?.userId
  const key = `form:${owner ?? 'unavailable'}:${scope}:${name}`
  const form = useForm<T>({ defaultValues: defaults as DefaultValues<T>, resolver })
  const values = useWatch({ control: form.control }) as T
  const [state, setState] = useState<PersistentState>(() => ({ key, ready: !owner, dirty: false, storageError: false, clientRef: newUuid() }))
  const active = useRef(key)
  const closed = useRef(false)
  // Fields the user typed before the stored draft had been read.
  const early = useRef<Partial<T>>({})
  const defaultsRef = useRef(defaults)
  const optionalFields = useRef('get' in options ? [] : options.optionalFields ?? [])
  // Compare form values, not the existence of a local draft. Keep the replay ID
  // in memory even after undoing the last edit.
  const changed = (snapshot: Record<string, string>) =>
    Object.entries(defaultsRef.current).some(([field, initial]) => (snapshot[field] ?? initial) !== initial)
  const storeRef = useRef(store)
  // Kept current in an effect, declared before the restore so it runs first.
  const versionRef = useRef(version)
  useEffect(() => { versionRef.current = version }, [version])
  const { reset, getValues, setValue, clearErrors } = form

  if (state.key !== key) {
    setState({ key, ready: !owner, dirty: false, storageError: false, clientRef: newUuid() })
  }

  useEffect(() => {
    active.current = key
    closed.current = false
    early.current = {}
    let cancelled = false
    if (!owner) return () => { cancelled = true }
    void queueDraft(key, async () => {
      let storageError = false
      let restored: z.infer<typeof envelope> | undefined
      try {
        const raw = await storeRef.current.get(key)
        const parsed = envelope.safeParse(raw)
        if (parsed.success) {
          for (const field of optionalFields.current) {
            parsed.data.values[field] ??= defaultsRef.current[field]
          }
        }
        const expected = versionRef.current
        if (
          parsed.success
          && Object.keys(defaultsRef.current).every(k => typeof parsed.data.values[k] === 'string')
          && (expected == null || parsed.data.version === expected)
        ) restored = parsed.data
        else if (raw !== undefined) await storeRef.current.clear(key)
      } catch { storageError = true }
      if (cancelled) return
      const clientRef = restored?.clientRef ?? newUuid()
      if (Object.keys(early.current).length > 0) {
        // Keystrokes that beat the restore are the latest intent for THOSE
        // fields: laid over the restored draft, not in place of it. The
        // restored clientRef is kept, so an uncertain earlier submit still
        // reconciles by id.
        const merged = { ...(restored?.values ?? getValues()), ...early.current } as T
        if (restored) reset(merged as DefaultValues<T>)
        setState({ key, ready: true, dirty: changed(merged), storageError, clientRef })
        try {
          if (!changed(merged)) await storeRef.current.clear(key)
          else await storeRef.current.set(key, { clientRef, savedAt: Date.now(), values: merged, ...versioned(versionRef.current) })
        } catch {
          if (!cancelled) setState(s => ({ ...s, storageError: true }))
        }
        return
      }
      const dirty = !!restored && changed(restored.values)
      reset((dirty ? restored!.values : defaultsRef.current) as DefaultValues<T>)
      setState({ key, ready: true, dirty, storageError, clientRef, restoredAt: dirty ? restored?.savedAt ?? null : undefined })
      if (restored && !dirty) {
        try { await storeRef.current.clear(key) }
        catch { if (!cancelled) setState(s => ({ ...s, storageError: true })) }
      }
    })
    return () => { cancelled = true }
  }, [key, owner, reset, getValues])

  function field<K extends keyof T & string>(name: K): [T[K], (value: T[K]) => void] {
    return [values[name] ?? defaults[name], value => {
      if (state.key !== key || closed.current) return
      // The API's refusal of this field is answered by the edit; a resolver re-checks it below.
      clearErrors(name as unknown as Path<T>)
      setValue(name as unknown as Path<T>, value as unknown as PathValue<T, Path<T>>, { shouldDirty: true, shouldValidate: true })
      if (!state.ready) {
        // Held in the form; the restore persists it once storage has answered.
        early.current = { ...early.current, [name]: value }
        setState(s => ({ ...s, dirty: true }))
        return
      }
      const snapshot = { ...getValues(), [name]: value }
      const dirty = changed(snapshot)
      setState(s => ({ ...s, dirty }))
      if (owner) void persist(snapshot)
    }]
  }

  // Manual and automatic saves share the queue, replay ID, timestamp and version.
  function persist(snapshot: T) {
    const clientRef = state.clientRef
    const version = versionRef.current
    return queueDraft(key, async () => {
      if (active.current !== key || closed.current || version !== versionRef.current) return false
      try {
        if (!changed(snapshot)) await storeRef.current.clear(key)
        else await storeRef.current.set(key, { clientRef, savedAt: Date.now(), values: snapshot, ...versioned(version) })
        if (active.current === key) setState(s => ({ ...s, storageError: false }))
        return true
      } catch {
        if (active.current === key) setState(s => ({ ...s, storageError: true }))
        return false
      }
    })
  }

  async function saveDraft() {
    if (!owner || !state.ready || state.key !== key || !state.dirty || closed.current) return false
    return persist({ ...getValues() })
  }

  async function clearDraft(submitted: boolean) {
    closed.current = true
    try { await queueDraft(key, () => storeRef.current.clear(key)) }
    catch {
      closed.current = false
      if (active.current !== key) return
      if (!submitted) {
        // Failed discard leaves the answers available for retry.
        setState(s => ({ ...s, storageError: true }))
        return
      }
      // The server write succeeded; only the local copy survived. It keeps its
      // clientRef, so resubmitting it reconciles by id instead of duplicating.
      reset(defaultsRef.current as DefaultValues<T>)
      setState({ key, ready: true, dirty: false, storageError: true, clientRef: newUuid() })
      return
    }
    closed.current = false
    if (active.current !== key) return
    reset(defaultsRef.current as DefaultValues<T>)
    setState({ key, ready: true, dirty: false, storageError: false, clientRef: newUuid() })
  }

  const finish = () => clearDraft(true)
  const discardDraft = () => clearDraft(false)

  /** A submit was tried: the screen's own checks may now show. Cleared by finish() (QA #7). */
  const touch = () => setState(s => (s.touched ? s : { ...s, touched: true }))

  const continueDraft = () => setState(s => ({ ...s, restoredAt: undefined }))
  return { ...form, field, values, finish, saveDraft, discardDraft, touch, continueDraft, ...state, touched: !!state.touched, ready: state.key === key && state.ready }
}
