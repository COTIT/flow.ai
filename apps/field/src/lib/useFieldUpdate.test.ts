import { act, renderHook, waitFor } from '@testing-library/react'
import { expect, test, vi } from 'vitest'
import { useFieldUpdate } from '@/lib/useFieldUpdate'

test('a waiting shell only activates when the user accepts the update', async () => {
  const worker = { postMessage: vi.fn() }
  const registration = Object.assign(new EventTarget(), { waiting: worker, installing: null })
  const serviceWorker = Object.assign(new EventTarget(), { ready: Promise.resolve(registration), controller: {} })
  vi.stubGlobal('navigator', { serviceWorker })
  try {
    const { result, unmount } = renderHook(useFieldUpdate)
    await waitFor(() => expect(result.current.waiting).toBe(worker))
    act(() => result.current.later())
    expect(result.current.waiting).toBeUndefined()
    expect(worker.postMessage).not.toHaveBeenCalled()
    act(() => { registration.dispatchEvent(new Event('updatefound')) })
    act(() => result.current.reload())
    expect(worker.postMessage).toHaveBeenCalledExactlyOnceWith({ type: 'SKIP_WAITING' })
    unmount()
  } finally {
    vi.unstubAllGlobals()
  }
})
