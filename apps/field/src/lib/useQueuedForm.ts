import { useSyncExternalStore } from 'react'
import { outboxSnapshot, subscribeOutbox } from '@/lib/outbox'

export function useOutbox() {
  return useSyncExternalStore(subscribeOutbox, outboxSnapshot)
}

export function useQueuedForm(clientRef: string) {
  return useOutbox().find(s => s.ref === clientRef && s.status !== 'failed')
}
