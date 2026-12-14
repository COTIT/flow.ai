import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { sessionStore } from '@verzo/api-client/session'
import { createApiClient } from '@verzo/api-client/client'
import type { FarmMe } from '@/lib/farmMe'
import type { OfflineScope } from '@/lib/offlineStorage'

const db = new Map<string, unknown>()
const store = {
  get: vi.fn(async (name: string) => structuredClone(db.get(name))),
  set: vi.fn(async (name: string, value: unknown) => { db.set(name, structuredClone(value)) }),
  clear: async (name: string) => { db.delete(name) },
  keys: async (start: string) => [...db.keys()].filter(k => k.startsWith(start)),
}
const membership = {
  id: 'm1', workspace_id: 'w1', role: 'field_officer', village_id: 'v1', village_name: 'Village',
  workspace_name: 'Field', display_name: 'Field', person_id: null,
}
const scope: OfflineScope = {
  userId: 'u1', owner: 'w1:u1', workspace: 'w1', token: 'session', grants: 'm1/field_officer/v1/',
  memberships: [membership],
}
const me: FarmMe = {
  user: { id: 'u1', email: null, phone: null, name: 'Officer' }, locale: 'en',
  memberships: [membership], must_change_password: false,
}
const other = { ...me, user: { ...me.user, id: 'other' } }
const options = { headers: { Authorization: 'Bearer session' }, signal: expect.any(AbortSignal) }
const live = vi.fn()
const register = vi.fn()
const revise = vi.fn()
const answer = vi.fn()
const upload = vi.fn()
vi.mock('@/lib/offlineStorage', async importOriginal => ({
  ...(await importOriginal<typeof import('@/lib/offlineStorage')>()), draftStorage: store, privateStore: () => store,
}))
vi.mock('@/lib/farmMe', () => ({ getFarmMe: () => live() }))
vi.mock('@/lib/plotDocuments', () => ({ uploadPlotDocuments: (...args: unknown[]) => upload(...args) }))
vi.mock('@verzo/api-client/endpoints/farm-records', () => ({
  farmRecordsRegister: (...args: unknown[]) => register(...args),
  farmRecordsHarvestReportsRevise: (...args: unknown[]) => revise(...args),
}))
vi.mock('@verzo/api-client/endpoints/farm-surveys', () => ({ farmSurveysAnswer: (...args: unknown[]) => answer(...args) }))
const { outboxSnapshot, restoreOutbox, sendOrQueue, syncOutbox } = await import('@/lib/outbox')
const { fieldIdentity, SessionChangedError, writeOptions } = await import('@/lib/offlineStorage')
await import('@/i18n')

async function signIn(identity: FarmMe = me, token = 'session', workspace = 'w1') {
  sessionStore.getState().signIn({ access_token: token, token_type: 'Bearer', workspace_ids: [workspace] })
  await fieldIdentity(async () => identity)
}

const registration = {
  kind: 'register' as const, body: { client_ref: 'reg', village_id: 'v1' }, files: [],
}
const survey = {
  kind: 'survey' as const, surveyId: 's1',
  body: { client_ref: 'survey', answers: { q1: 'response' }, assisted_person_id: 'p1', farmer_consented: true },
}
const harvest = {
  kind: 'harvest' as const, cycleId: 'c1', villageId: 'v1', reportId: 'r1',
  body: { client_ref: 'harvest', kind: 'actual', quantity_kg: '12.70', source: 'field_verified' },
}
const connected = (value: boolean) => vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(value)
const offline = { isAxiosError: true }
const lost = async () => { throw offline }

beforeEach(async () => {
  vi.clearAllMocks()
  db.clear()
  await signIn()
  live.mockResolvedValue(me)
  register.mockResolvedValue({ data: { plot_id: 'plot' } })
  await restoreOutbox(scope)
})
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  sessionStore.getState().signOut()
})

test('disconnected submits never report success or send, survive reload and replay their original IDs once', async () => {
  connected(false)
  const send = vi.fn()
  for (const write of [registration, harvest, survey, registration]) {
    await expect(sendOrQueue(write, send)).rejects.toThrow(/Saved on this device/)
  }
  expect(send).not.toHaveBeenCalled()
  expect(db.size).toBe(3)
  await restoreOutbox(scope)
  await syncOutbox(scope)
  expect(live).not.toHaveBeenCalled()
  connected(true)
  await Promise.all([syncOutbox(scope), syncOutbox(scope)])
  expect(register).toHaveBeenCalledExactlyOnceWith('w1', registration.body, options)
  expect(revise).toHaveBeenCalledExactlyOnceWith('w1', 'c1', harvest.body, options)
  expect(answer).toHaveBeenCalledExactlyOnceWith('w1', 's1', survey.body, options)
  expect(db.size).toBe(0)
  expect(outboxSnapshot().every(row => row.status === 'sent')).toBe(true)
})

test('lost reply uses the original immutable payload, definitive server refusals stay editable', async () => {
  await expect(sendOrQueue(harvest, lost)).rejects.toThrow()
  await expect(sendOrQueue({ ...harvest, body: { ...harvest.body, quantity_kg: '99' } }, lost)).rejects.toThrow()
  revise.mockRejectedValueOnce({ response: { status: 422 } })
  await syncOutbox(scope)
  expect(revise).toHaveBeenCalledWith('w1', 'c1', harvest.body, options)
  expect(outboxSnapshot()[0].status).toBe('failed')
  await syncOutbox(scope)
  expect(revise).toHaveBeenCalledTimes(1)
  await expect(sendOrQueue(harvest, async () => 'corrected')).resolves.toBe('corrected')
  expect(db.size).toBe(0)
})

test('access loss, a different user, and a different village cannot replay', async () => {
  await expect(sendOrQueue(registration, lost)).rejects.toThrow()
  for (const changed of [
    { memberships: [] }, { user: { ...me.user, id: 'other' } }, { must_change_password: true },
    { memberships: [{ ...membership, village_id: 'other' }] },
    { memberships: [{ ...membership, workspace_id: 'other' }] },
  ]) {
    live.mockResolvedValueOnce({ ...me, ...changed })
    await syncOutbox(scope, true)
    expect(register).not.toHaveBeenCalled()
  }
  sessionStore.getState().signOut()
  expect(outboxSnapshot()).toHaveLength(0)
  await signIn(other, 'different')
  expect(outboxSnapshot()).toHaveLength(0)
})

test('a refused write never enters the queue, storage failure never claims a queued save', async () => {
  const refused = { response: { status: 403 } }
  await expect(sendOrQueue(registration, async () => { throw refused })).rejects.toBe(refused)
  store.set.mockRejectedValueOnce(new Error('Quota exceeded'))
  await expect(sendOrQueue(registration, lost)).rejects.toThrow(/Could not save/)
  expect(db.size).toBe(0)
  expect(outboxSnapshot()).toHaveLength(0)
})

test('only remaining documents replay after registration commits', async () => {
  const files = ['one', 'two'].map(id => ({ id, name: id, blob: new Blob(), size: 0, type: 'image/png' }))
  await expect(sendOrQueue({ ...registration, files }, lost)).rejects.toThrow()
  upload.mockResolvedValueOnce({ filed: ['one'] }).mockResolvedValueOnce({ filed: [] })
  await syncOutbox(scope)
  expect(outboxSnapshot()[0].status).toBe('documents')
  upload.mockResolvedValueOnce({ filed: ['two'] })
  await syncOutbox(scope, true)
  expect(register).toHaveBeenCalledTimes(1)
  expect(upload.mock.calls.map(call => call[2][0].id)).toEqual(['one', 'two', 'two'])
  expect(db.size).toBe(0)
})

test('switching accounts behind a Web Lock stops the old submission before reading or sending', async () => {
  let unlock!: () => void
  const gate = new Promise<void>(resolve => { unlock = resolve })
  vi.stubGlobal('navigator', {
    onLine: true,
    locks: { request: async (_name: string, work: () => Promise<unknown>) => { await gate; return work() } },
  })
  const send = vi.fn()
  const pending = sendOrQueue(registration, send)
  await signIn(other, 'different')
  unlock()
  await expect(pending).rejects.toThrow('Session changed')
  expect(store.get).not.toHaveBeenCalled()
  expect(send).not.toHaveBeenCalled()
  expect(db.size).toBe(0)
})

test.each([
  ['account', () => signIn(other)],
  ['token', () => signIn(me, 'renewed')],
  ['workspace', () => signIn(me, 'session', 'w2')],
  ['grants', () => signIn({ ...me, memberships: [{ ...membership, village_id: 'v2' }] })],
  ['logout', () => sessionStore.getState().signOut()],
] as const)('a changed %s during a storage read prevents dispatch', async (kind, change) => {
  const send = vi.fn()
  store.get.mockImplementationOnce(async () => {
    await change()
    if (kind === 'account') throw new Error('Session changed')
    return undefined
  })
  await expect(sendOrQueue(registration, send)).rejects.toThrow('Session changed')
  expect(send).not.toHaveBeenCalled()
  expect(db.size).toBe(0)
})

test('a session refusal from storage never falls back to sending online', async () => {
  const send = vi.fn()
  store.get.mockRejectedValueOnce(new SessionChangedError())
  await expect(sendOrQueue(registration, send)).rejects.toThrow('Session changed')
  expect(send).not.toHaveBeenCalled()
})

test('an unavailable local store still allows online writes for the original session', async () => {
  store.get.mockRejectedValueOnce(new Error('Storage unavailable'))
  await expect(sendOrQueue(registration, async bound => bound?.owner)).resolves.toBe(scope.owner)
})

test('an account change while registering blocks success callbacks and document replay', async () => {
  const switched = async () => {
    await signIn(other, 'different')
    return { data: { plot_id: 'plot' } }
  }
  const success = vi.fn()
  await expect(sendOrQueue(registration, switched).then(success)).rejects.toThrow('Session changed')
  expect(success).not.toHaveBeenCalled()

  await signIn()
  const files = [{ id: 'one', name: 'one', blob: new Blob(), size: 0, type: 'image/png' }]
  await expect(sendOrQueue({ ...registration, files }, lost)).rejects.toThrow(/Saved on this device/)
  register.mockImplementationOnce(switched)
  await expect(syncOutbox(scope)).rejects.toThrow('Session changed')
  expect(upload).not.toHaveBeenCalled()
  expect(db.size).toBe(1)
})

test('Axios preserves the captured bearer and cancels a switch before dispatch', async () => {
  const client = createApiClient({ baseURL: '/', getToken: () => 'later' })
  const adapter = vi.fn(async config => ({ data: null, status: 200, statusText: 'OK', headers: {}, config }))
  client.defaults.adapter = adapter
  await client.post('/', {}, ...writeOptions(scope))
  expect(adapter.mock.calls[0][0].headers.get('Authorization')).toBe('Bearer session')
  const pending = client.post('/', {}, ...writeOptions(scope))
  sessionStore.getState().signOut()
  await expect(pending).rejects.toMatchObject({ code: 'ERR_CANCELED' })
  expect(adapter).toHaveBeenCalledTimes(1)
})
