import { useEffect, useState } from 'react'

// Vite PWA registers the shell. Keep the current worker until the user is
// ready to reload, including when the update arrived in another tab.
export function useFieldUpdate() {
  const [waiting, setWaiting] = useState<ServiceWorker>()
  useEffect(() => {
    if (!('serviceWorker' in navigator)) return
    const events = new AbortController()
    const { signal } = events
    void navigator.serviceWorker.ready.then(registration => {
      if (signal.aborted) return
      const check = () => {
        if (registration.waiting && navigator.serviceWorker.controller) setWaiting(registration.waiting)
      }
      const watch = () => {
        registration.installing?.addEventListener('statechange', check, { signal })
        check()
      }
      registration.addEventListener('updatefound', watch, { signal })
      watch()
    })
    return () => events.abort()
  }, [])
  return {
    waiting,
    later: () => setWaiting(undefined),
    reload: () => {
      if (!waiting) return
      navigator.serviceWorker.addEventListener('controllerchange', () => window.location.reload(), { once: true })
      waiting.postMessage({ type: 'SKIP_WAITING' })
    },
  }
}
