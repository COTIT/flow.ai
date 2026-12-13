"use client"
import { useSyncExternalStore } from "react"
import { useUsersMe } from "@verzo/api-client/endpoints/users"
import { useWorkspace } from "@/lib/use-scene-data"

const event = "sayla:preferences"
function subscribe(refresh: () => void) {
  window.addEventListener(event, refresh)
  window.addEventListener("storage", refresh)
  return () => {
    window.removeEventListener(event, refresh)
    window.removeEventListener("storage", refresh)
  }
}
// Store only layout choices, scoped to the signed-in member and workspace.
const memory = new Map<string, string>()
export function usePreference(name: string) {
  const user = useUsersMe().data?.data.user.id
  const ws = useWorkspace()
  const key = user && ws ? JSON.stringify(["flow", user, ws, name]) : ""
  const value = useSyncExternalStore(
    subscribe,
    () => {
      if (!key) return null
      try {
        return memory.get(key) ?? localStorage.getItem(key)
      } catch {
        return memory.get(key) ?? null
      }
    },
    () => null
  )
  function save(next: string) {
    if (!key) return
    try {
      localStorage.setItem(key, next)
      memory.delete(key)
    } catch {
      memory.set(key, next)
    }
    window.dispatchEvent(new Event(event))
  }
  return { key, value, save }
}
export function Wordmark() {
  return <span role="img" aria-label="Sayla" className="sayla-logo" />
}
