import { farmRecordsHarvestReportsRevise, farmRecordsRegister } from '@verzo/api-client/endpoints/farm-records'
import { farmSurveysAnswer } from '@verzo/api-client/endpoints/farm-surveys'
import type { HarvestRevision, RegistrationRequest, ResponseRequest } from '@verzo/api-client/model'
import i18next from 'i18next'

import { apiStatus, isNoAnswer } from '@/lib/apiError'
import { getFarmMe, type FarmMe } from '@/lib/farmMe'
import { assertOfflineScope, offlineScope, privateStore, SessionChangedError, writeOptions, type OfflineScope } from '@/lib/offlineStorage'
import { uploadPlotDocuments, type DraftFile } from '@/lib/plotDocuments'
import { queueDraft } from '@/lib/drafts'

type Write =
  | { kind: 'register'; body: RegistrationRequest; files: DraftFile[] }
  | { kind: 'harvest'; body: HarvestRevision & { client_ref: string }; cycleId: string; villageId: string; reportId: string }
  | { kind: 'survey'; body: ResponseRequest & { assisted_person_id?: string }; surveyId: string }

type Entry = Write & { created: number; grants: string; refused?: boolean; plotId?: string }
type Summary = { ref: string; kind: Write['kind']; created: number; status: 'pending' | 'failed' | 'sent' | 'documents'; href: string }
const prefix = 'outbox:'
const listeners = new Set<() => void>()
const empty: readonly Summary[] = []
let state: readonly Summary[] = empty
let owner: string | undefined

export function subscribeOutbox(listener: () => void) {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}
export function outboxSnapshot() {
  return owner && offlineScope()?.owner === owner ? state : empty
}

function summary(entry: Entry): Summary {
  const ref = entry.body.client_ref
  const href = entry.kind === 'register' ? '/officer/register?draft=' + encodeURIComponent(ref)
    : entry.kind === 'harvest' ? '/officer/cycles/' + encodeURIComponent(entry.cycleId)
    : entry.body.assisted_person_id ? '/officer/people/' + encodeURIComponent(entry.body.assisted_person_id)
    : '/farm/surveys/' + encodeURIComponent(entry.surveyId)
  return {
    ref, kind: entry.kind, created: entry.created, href,
    status: entry.plotId ? 'documents' : entry.refused ? 'failed' : 'pending',
  }
}

function publish(scope: OfflineScope, next: readonly Summary[]) {
  if (offlineScope()?.token !== scope.token || offlineScope()?.owner !== scope.owner) return
  owner = scope.owner
  state = next
  for (const listener of listeners) listener()
}

function update(scope: OfflineScope, item: Summary) {
  publish(scope, [...outboxSnapshot().filter(s => s.ref !== item.ref), item])
}

export async function restoreOutbox(scope: OfflineScope) {
  const store = privateStore(scope)
  const keys = await store.keys(prefix)
  const entries: Summary[] = []
  for (const key of keys) {
    const entry = await store.get(key) as Entry | undefined
    if (entry) entries.push(summary(entry))
  }
  publish(scope, entries.sort((a, b) => a.created - b.created))
}

async function locked<T>(scope: OfflineScope, ref: string, work: () => Promise<T>): Promise<T> {
  const key = scope.owner + ':' + prefix + ref
  return await (navigator.locks ? navigator.locks.request(key, work) : queueDraft(key, work))
}

// A queued submission rejects its mutation: no success callback, login card,
// voucher or cleared draft before the server actually confirms the write.
export async function sendOrQueue<T>(write: Write, send: (scope?: OfflineScope) => Promise<T>): Promise<T> {
  const scope = offlineScope()
  if (!scope) return send()
  const ref = write.body.client_ref
  const store = privateStore(scope)
  const name = prefix + ref
  const confirmed = await locked(scope, ref, async () => {
    assertOfflineScope(scope)
    // An unavailable local store need not prevent an online submission. A
    // changed login must stop it, even when the read rejected or found no row.
    const saved = await store.get(name).catch(error => {
      if (error instanceof SessionChangedError) throw error
      return undefined
    }) as Entry | undefined
    assertOfflineScope(scope)
    if (saved && (!saved.refused || saved.plotId)) {
      update(scope, summary(saved))
      throw new Error(i18next.t('offline.queued'))
    }
    if (navigator.onLine) {
      try {
        const result = await send(scope)
        assertOfflineScope(scope)
        if (saved) {
          await store.clear(name)
          update(scope, { ...summary(saved), status: 'sent' })
        }
        return result
      } catch (error) {
        if (!isNoAnswer(error)) throw error
      }
    }
    assertOfflineScope(scope)
    const entry: Entry = { ...write, created: Date.now(), grants: scope.grants }
    try {
      await store.set(name, entry)
    } catch {
      throw new Error(i18next.t('offline.storageError'))
    }
    update(scope, summary(entry))
    throw new Error(i18next.t('offline.queued'))
  })
  assertOfflineScope(scope)
  return confirmed
}

export function mayReplay(scope: OfflineScope, me: FarmMe, entry: Entry): boolean {
  if (me.user.id !== scope.userId || me.must_change_password || entry.grants !== scope.grants) return false
  return me.memberships.some(m => {
    if (m.workspace_id !== scope.workspace || !scope.memberships.some(old =>
      old.id === m.id && old.role === m.role && old.village_id === m.village_id && old.person_id === m.person_id)) return false
    if (entry.kind === 'survey') return entry.body.assisted_person_id ? m.role === 'field_officer' : m.role === 'farmer'
    if (entry.kind === 'harvest' && (m.role === 'admin' || m.role === 'ops')) return true
    return m.role === 'field_officer' && m.village_id === (entry.kind === 'register' ? entry.body.village_id : entry.villageId)
  })
}

async function replay(scope: OfflineScope, entry: Entry) {
  const workspace = scope.workspace
  switch (entry.kind) {
    case 'harvest':
      await farmRecordsHarvestReportsRevise(workspace, entry.cycleId, entry.body, ...writeOptions(scope))
      break
    case 'survey':
      await farmSurveysAnswer(workspace, entry.surveyId, entry.body, ...writeOptions(scope))
      break
    case 'register': {
      if (!entry.plotId) {
        const result = await farmRecordsRegister(workspace, entry.body, ...writeOptions(scope))
        if (!entry.files.length) return
        entry.plotId = result.data.plot_id ?? undefined
        if (!entry.plotId) throw new Error('Missing plot')
      }
      while (entry.files.length) {
        assertOfflineScope(scope)
        const file = entry.files[0]
        const result = await uploadPlotDocuments(entry.body.village_id, entry.plotId, [file])
        if (!result.filed.includes(file.id)) throw new Error('Document not filed')
        entry.files.shift()
      }
      break
    }
  }
}

async function clearConfirmedDraft(scope: OfflineScope, entry: Entry) {
  const store = privateStore(scope)
  const ref = entry.body.client_ref
  if (entry.kind === 'register') {
    for (const name of ['register:', 'register-docs:']) {
      await queueDraft(name + ref, () => store.clear(name + ref))
    }
    return
  }
  const suffix = entry.kind === 'harvest' ? 'harvest_report:' + entry.reportId + ':officer-edit'
    : [entry.surveyId, entry.body.assisted_person_id, 'survey-answers'].filter(Boolean).join(':')
  const name = 'form:' + scope.userId + ':' + suffix
  await queueDraft(name, async () => {
    const draft = await store.get(name) as { clientRef: string } | undefined
    if (draft?.clientRef === ref) await store.clear(name)
  })
}

export async function syncOutbox(scope: OfflineScope, manual = false) {
  const store = privateStore(scope)
  const pending = outboxSnapshot().filter(s => s.status !== 'sent' && (manual || s.status !== 'failed'))
  if (!pending.length || !navigator.onLine) return false
  assertOfflineScope(scope)
  const me = await getFarmMe() // Always live, never the offline session snapshot.
  assertOfflineScope(scope)
  let changed = false
  for (const item of pending) {
    if (!navigator.onLine) break
    await locked(scope, item.ref, async () => {
      const name = prefix + item.ref
      const entry = await store.get(name) as Entry | undefined
      assertOfflineScope(scope)
      if (!entry) {
        update(scope, { ...item, status: 'sent' })
        changed = true
        return
      }
      if (!mayReplay(scope, me, entry)) {
        update(scope, { ...item, status: 'failed' })
        changed = true
        return
      }
      try {
        await replay(scope, entry)
      } catch (error) {
        assertOfflineScope(scope)
        const status = apiStatus(error)
        if (status === 401) throw error
        entry.refused = !!status && status >= 400 && status < 500 && status !== 429 && status !== 408
        await store.set(name, entry)
        update(scope, summary(entry))
        return
      }
      assertOfflineScope(scope)
      await clearConfirmedDraft(scope, entry)
      await store.clear(name)
      update(scope, { ...item, status: 'sent' })
      changed = true
    })
  }
  return changed
}
