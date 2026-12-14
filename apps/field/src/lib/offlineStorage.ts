import { sessionStore } from '@sayla/api-client/session'
import type { FarmMe } from '@/lib/farmMe'
import { apiStatus, isNoAnswer } from '@/lib/apiError'

const DB_NAME = 'ruaha360'
const STORE_NAME = 'drafts'

function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DB_NAME, 1)
    request.onupgradeneeded = () => {
      const db = request.result
      if (!db.objectStoreNames.contains(STORE_NAME)) db.createObjectStore(STORE_NAME)
    }
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error ?? new Error('could not open IndexedDB'))
  })
}

function tx<T>(mode: IDBTransactionMode, run: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  return openDb().then(
    (db) =>
      new Promise<T>((resolve, reject) => {
        const transaction = db.transaction(STORE_NAME, mode)
        const request = run(transaction.objectStore(STORE_NAME))
        transaction.oncomplete = () => { db.close(); resolve(request.result) }
        transaction.onabort = () => { db.close(); reject(transaction.error ?? new Error('IndexedDB transaction aborted')) }
        request.onerror = () => reject(request.error ?? new Error('IndexedDB request failed'))
      }),
  )
}

const raw = {
  get: (key: string): Promise<unknown> => tx('readonly', s => s.get(key)),
  set: async (key: string, value: unknown) => { await tx('readwrite', s => s.put(value, key)) },
  clear: async (key: string) => { await tx('readwrite', s => s.delete(key)) },
}

const encode = (s: string) => new TextEncoder().encode(s)

type Cipher = { iv: Uint8Array<ArrayBuffer>; data: ArrayBuffer }
type Sealed = { json: Cipher; files: Cipher[] }

export async function seal(key: CryptoKey, name: string, value: unknown): Promise<Sealed> {
  const encrypt = async (bytes: BufferSource, part: string) => {
    const iv = crypto.getRandomValues(new Uint8Array(12))
    const data = await crypto.subtle.encrypt({ name: 'AES-GCM', iv, additionalData: encode(name + part) }, key, bytes)
    return { iv, data }
  }
  const files: Blob[] = []
  const json = JSON.stringify(value, (_, v) =>
    v instanceof Blob ? { blobIndex: files.push(v) - 1, mime: v.type } : v)
  return {
    json: await encrypt(encode(json), ':json'),
    files: await Promise.all(files.map(async (file, i) => encrypt(await file.arrayBuffer(), ':' + i))),
  }
}

export async function unseal(key: CryptoKey, name: string, value: Sealed): Promise<unknown> {
  const decrypt = ({ iv, data }: Cipher, part: string) =>
    crypto.subtle.decrypt({ name: 'AES-GCM', iv, additionalData: encode(name + part) }, key, data)
  const json = new TextDecoder().decode(await decrypt(value.json, ':json'))
  const files = await Promise.all(value.files.map((file, i) => decrypt(file, ':' + i)))
  return JSON.parse(json, (_, v) => v && typeof v === 'object' && Number.isInteger(v.blobIndex) && files[v.blobIndex]
    ? new Blob([files[v.blobIndex]], { type: v.mime }) : v)
}

// Drafts and pending writes survive a renewed login by the same account. The
// browser stores a non-exportable key per principal, never the bearer token.
async function accountKey(owner: string): Promise<CryptoKey> {
  const name = 'offline-key:' + owner
  const existing = await raw.get(name)
  if (existing) return existing as CryptoKey
  const key = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt'])
  try {
    await tx('readwrite', s => s.add(key, name))
    return key
  } catch (error) {
    // Another tab may have won the first write.
    const saved = await raw.get(name)
    if (!saved) throw error
    return saved as CryptoKey
  }
}

export type OfflineScope = {
  owner: string
  userId: string
  workspace: string
  token: string
  grants: string
  memberships: FarmMe['memberships']
}
let active: OfflineScope | undefined
let writes = new AbortController()

function setScope(next?: OfflineScope) {
  if (active && (active.owner !== next?.owner || active.token !== next.token || active.grants !== next.grants)) {
    writes.abort()
    writes = new AbortController()
  }
  active = next
}

sessionStore.subscribe(({ token, workspaceId }) => {
  if (active && (active.token !== token || active.workspace !== workspaceId)) setScope()
})

export function offlineScope() {
  const { token, workspaceId } = sessionStore.getState()
  return active?.token === token && active.workspace === workspaceId ? active : undefined
}

export class SessionChangedError extends Error {
  constructor() { super('Session changed') }
}

export function assertOfflineScope(scope: OfflineScope) {
  const current = offlineScope()
  if (!current || current.owner !== scope.owner || current.userId !== scope.userId
    || current.workspace !== scope.workspace || current.token !== scope.token || current.grants !== scope.grants) {
    throw new SessionChangedError()
  }
}

// Axios resolves the default bearer in an asynchronous interceptor. Pin the
// credential checked here so it cannot pick up a later login during dispatch.
export function writeOptions(scope?: OfflineScope): [] | [{ headers: { Authorization: string }; signal: AbortSignal }] {
  if (!scope) return []
  assertOfflineScope(scope)
  return [{ headers: { Authorization: 'Bearer ' + scope.token }, signal: writes.signal }]
}

function bind(me: FarmMe, token: string, workspace: string) {
  const memberships = me.memberships.filter(m => m.workspace_id === workspace)
  const grants = memberships.map(m => [m.id, m.role, m.village_id, m.person_id].join('/')).sort().join(',')
  setScope(!me.must_change_password && memberships.length > 0
    ? { token, workspace, userId: me.user.id, owner: workspace + ':' + me.user.id, grants, memberships }
    : undefined)
}

const DAY = 24 * 60 * 60 * 1000
async function sessionKey(token: string) {
  const hash = await crypto.subtle.digest('SHA-256', encode('field:session:' + token))
  return crypto.subtle.importKey('raw', hash, 'AES-GCM', false, ['encrypt', 'decrypt'])
}

// A prepared form may reopen for one day with the same login. Never use a
// snapshot after an HTTP refusal, or to authorize sending anything.
export async function fieldIdentity(fetchMe: () => Promise<FarmMe>): Promise<FarmMe> {
  const { token, workspaceId } = sessionStore.getState()
  if (!token || !workspaceId) return fetchMe()
  const name = 'offline-session:' + workspaceId
  let me: FarmMe
  try {
    me = await fetchMe()
  } catch (error) {
    if (!isNoAnswer(error)) {
      if (apiStatus(error) === 401 || apiStatus(error) === 403) {
        setScope()
        await raw.clear(name).catch(() => {})
      }
      throw error
    }
    try {
      const saved = await raw.get(name)
      const snapshot = await unseal(await sessionKey(token), name, saved as Sealed) as { me: FarmMe; expires: number }
      if (snapshot.expires <= Date.now()) throw error
      me = snapshot.me
    } catch { throw error }
    if (sessionStore.getState().token !== token || sessionStore.getState().workspaceId !== workspaceId) throw error
    bind(me, token, workspaceId)
    return me
  }
  if (sessionStore.getState().token !== token || sessionStore.getState().workspaceId !== workspaceId) throw new SessionChangedError()
  bind(me, token, workspaceId)
  try {
    const scope = offlineScope()
    if (scope?.memberships.some(m => m.role === 'field_officer' || m.role === 'farmer')) {
      const snapshot = {
        me: { ...me, user: { ...me.user, email: null, phone: null }, memberships: scope.memberships },
        expires: Date.now() + DAY,
      }
      await raw.set(name, await seal(await sessionKey(token), name, snapshot))
    } else {
      await raw.clear(name)
    }
  } catch { await raw.clear(name).catch(() => {}) }
  return me
}

export function privateStore(scope: OfflineScope) {
  const prefix = 'private:' + scope.owner + ':'
  const check = () => assertOfflineScope(scope)
  return {
    async get(key: string) {
      check()
      const saved = await raw.get(prefix + key)
      check()
      if (!saved) return undefined
      const value = await unseal(await accountKey(scope.owner), prefix + key, saved as Sealed)
      check()
      return value
    },
    async set(key: string, value: unknown) {
      check()
      const saved = await seal(await accountKey(scope.owner), prefix + key, value)
      check()
      await raw.set(prefix + key, saved)
    },
    async clear(key: string) {
      check()
      await raw.clear(prefix + key)
    },
    async keys(start: string) {
      check()
      const range = IDBKeyRange.bound(prefix + start, prefix + start + '\uffff')
      const keys = await tx('readonly', s => s.getAllKeys(range))
      return keys.map(k => String(k).slice(prefix.length))
    },
  }
}

function forDraft(key: string) {
  if (!/^(register(-docs)?:|form:.*(:survey-answers|:harvest_report:.*:officer-edit)$)/.test(key)) return raw
  const scope = offlineScope()
  if (!scope) throw new Error('No active field session')
  return privateStore(scope)
}

export const draftStorage = {
  get: async (key: string) => forDraft(key).get(key),
  set: async (key: string, value: unknown) => forDraft(key).set(key, value),
  clear: async (key: string) => forDraft(key).clear(key),
}

// Only form inputs opt in. No cache of API responses, verification or payments.
export async function prepared<T>(name: string, read: () => Promise<T>, project: (data: T) => T = data => data): Promise<T> {
  const scope = offlineScope()
  if (!scope?.memberships.some(m => m.role === 'field_officer' || m.role === 'farmer')) return read()
  const store = privateStore(scope)
  const key = 'prepared:' + name
  try {
    const data = await read()
    await store.set(key, { data: project(data), expires: Date.now() + DAY, grants: scope.grants }).catch(() => {})
    return data
  } catch (error) {
    if (!isNoAnswer(error)) {
      if ([401, 403, 404].includes(apiStatus(error) ?? 0)) await store.clear(key).catch(() => {})
      throw error
    }
    const saved = await store.get(key).catch(() => undefined) as { data: T; expires: number; grants: string } | undefined
    if (saved && saved.expires > Date.now() && saved.grants === scope.grants) return saved.data
    throw error
  }
}
