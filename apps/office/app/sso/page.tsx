"use client"

import { useEffect, useRef, useState } from "react"
import { NoAccess } from "@/components/states"
import { useTranslations } from "next-intl"
import { authorizationRequest } from "@sayla/api-client/browser"
import { authBrowserAuthorize } from "@sayla/api-client/endpoints/auth"
import { useSession } from "@sayla/api-client/auth"
import { sessionStore } from "@sayla/api-client/session"

/** Callback is fixed by client. Field and POS retain their own signed-out experiences. */
export default function SignInBridge() {
  const ready = useSession((s) => s.hydrated)
  const missingWorkspace = useSession(
    (s) => s.token?.startsWith("browser.office.") && !s.workspaceId
  )
  const denied = ready && missingWorkspace && typeof window !== "undefined" &&
    authorizationRequest(location.origin, location.search)?.client === "flow"
  const started = useRef(false)
  const [failed, setFailed] = useState<"denied" | "retry" | null>(null)
  const t = useTranslations("common")
  useEffect(() => {
    if (!ready || started.current) return
    started.current = true
    const request = authorizationRequest(location.origin, location.search)
    if (!request) {
      location.replace("/")
      return
    }
    const { token, workspaceId } = sessionStore.getState()
    const login = () => {
      if (request.client === "flow") {
        location.replace(
          "/login?next=" + encodeURIComponent("/sso" + location.search)
        )
      } else location.replace(request.callback())
    }
    if (!token?.startsWith("browser.office.")) {
      login()
      return
    }
    if (!workspaceId) {
      if (request.client !== "flow") location.replace(request.callback())
      return
    }
    void authBrowserAuthorize({
      client: request.client,
      challenge: request.challenge,
      workspace_id: workspaceId,
    })
      .then(({ data }) => location.replace(request.callback(data.code)))
      .catch((error) => {
        if (error?.response?.status === 401) login()
        else if (request.client !== "flow") location.replace(request.callback())
        else setFailed(error?.response?.status === 403 ? "denied" : "retry")
      })
  }, [ready])
  return (
    <main className="grid min-h-svh place-items-center">
      {denied || failed === "denied" ? (
        <NoAccess />
      ) : failed ? (
        <button className="p-4 underline" onClick={() => location.reload()}>
          {t("error")}
        </button>
      ) : (
        <p role="status">{t("loading")}</p>
      )}
    </main>
  )
}
