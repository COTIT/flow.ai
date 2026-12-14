"use client"

import * as React from "react"
import { useRouter } from "next/navigation"
import { useTranslations } from "next-intl"

import {
  browserEnabled,
  startSignIn,
  takeSignIn,
  takeReturnPath,
} from "@sayla/api-client/browser"
import {
  tillSso,
  useTillLogin,
  useTillLoginUsers,
} from "@sayla/api-client/endpoints/till"
import type { TillUserBrief } from "@sayla/api-client/model"
import { Button } from "@sayla/ui/components/button"
import { EmptyState } from "@sayla/ui/components/empty-state"
import { Notice } from "@sayla/ui/components/notice"
import { Skeleton } from "@sayla/ui/components/skeleton"
import { AuthTop } from "@/components/auth-top"
import { Keypad, type PadKey } from "@/components/keypad"
import { loginPath } from "@/lib/login-path"
import { deviceAuth, tillStore, useTill } from "@/lib/till-store"

/** "AM" for Amina, "JM" for John Mwita: the tile's avatar. */
function initials(name: string) {
  const words = name.trim().split(/\s+/)
  return (
    words.length > 1 ? words[0]![0]! + words.at(-1)![0]! : name.slice(0, 2)
  ).toUpperCase()
}

/** shortcut: the old input's limit; the API judges the PIN (4 to 8 digits). */
const MAX_PIN = 8

/** Till user tiles and a PIN pad; the PIN goes with the device key. */
export default function LoginPage() {
  const t = useTranslations()
  const router = useRouter()
  const hydrated = useTill((s) => s.hydrated)
  const device = useTill((s) => s.device)
  const session = useTill((s) => s.session)
  const ended = useTill((s) => s.ended)
  const [user, setUser] = React.useState<TillUserBrief | null>(null)
  const [pin, setPin] = React.useState("")
  const [staff, setStaff] = React.useState<
    "checking" | "disabled" | "ready" | "failed" | "locked"
  >("checking")
  const checked = React.useRef(false)
  const destination = React.useRef("/sale")

  const users = useTillLoginUsers(device?.workspaceId ?? "", {
    query: { enabled: Boolean(device), retry: false },
    request: deviceAuth(device),
  })
  const login = useTillLogin({
    request: deviceAuth(device),
    mutation: {
      onSuccess: ({ data }) => tillStore.getState().signIn(data),
      onError: () => setPin(""),
    },
  })

  React.useEffect(() => {
    if (!hydrated) return
    if (!device) router.replace("/setup")
    else if (session) router.replace(destination.current)
  }, [hydrated, device, session, router])

  // A single attempt per visit, including React's development effect replay.
  // Record the attempt before redirect so a lost callback cannot create a loop.
  React.useEffect(() => {
    if (!device || session || !users.isSuccess || checked.current) return
    checked.current = true
    async function check() {
      destination.current = loginPath(
        new URLSearchParams(location.search).get("next")
      )
      if (!device || !browserEnabled("till")) return setStaff("disabled")
      const grant = await takeSignIn("till")
      const current = tillStore.getState()
      if (current.session || current.device?.deviceKey !== device.deviceKey)
        return
      const attempted = sessionStorage.getItem("sayla.till.signIn")
      sessionStorage.removeItem("sayla.till.signIn")
      if (attempted) destination.current = loginPath(attempted)
      if (grant === "anonymous") return setStaff("ready")
      if (!grant) {
        if (attempted || current.manualLogin) return setStaff("ready")
        sessionStorage.setItem("sayla.till.signIn", destination.current)
        await startSignIn("till", destination.current)
        return
      }
      destination.current = loginPath(takeReturnPath())
      const { data } = await tillSso(device.workspaceId, grant, {
        ...deviceAuth(device),
        timeout: 10000,
      })
      const latest = tillStore.getState()
      if (!latest.session && latest.device?.deviceKey === device.deviceKey)
        latest.signIn(data)
    }
    void check().catch((error) =>
      setStaff(error?.response?.status === 429 ? "locked" : "failed")
    )
  }, [device, session, users.isSuccess])

  if (!hydrated || !device) return null
  const checking = users.isSuccess && staff === "checking"

  const keyRefused = [401, 403, 404].includes(
    users.error?.response?.status ?? 0
  )
  const status = login.error?.response?.status
  const error = !login.error
    ? null
    : status === 401
      ? t("login.wrongPin")
      : status === 429
        ? t("login.locked")
        : status === 422
          ? t("login.pinFormat")
          : t("common.error")

  const pick = (u: TillUserBrief | null) => {
    login.reset()
    setPin("")
    setUser(u)
  }
  const press = (k: PadKey) =>
    setPin((p) =>
      k === "back"
        ? p.slice(0, -1)
        : k === "clear"
          ? ""
          : (p + k).slice(0, MAX_PIN)
    )
  const submit = () => {
    if (checking || !user || !pin || login.isPending) return
    login.mutate({
      workspace: device.workspaceId,
      data: { till_user_id: user.id, pin },
    })
  }
  const dots = Math.max(4, pin.length)

  return (
    <div className="till">
      <AuthTop />
      <main className="split">
        <section className="till-card gap-3.5" aria-labelledby="login-title">
          <div>
            <h1 id="login-title" className="till-h3">
              {t("login.title")}
            </h1>
            <p className="text-[13px] text-muted-foreground">
              {t("login.tap")}
            </p>
          </div>
          {/* Room for the empty state, so the PIN card below (portrait) never jumps. */}
          <div className="flex min-h-[174px] flex-col gap-3.5">
            {keyRefused ? (
              <>
                <Notice variant="error" title={t("login.keyRefused")} />
                <Button
                  className="btn-64 w-full"
                  onClick={() => {
                    tillStore.getState().unpair()
                    router.replace("/setup")
                  }}
                >
                  {t("login.setupAgain")}
                </Button>
              </>
            ) : users.isError ? (
              <Notice variant="error" title={t("login.usersFailed")} />
            ) : users.isPending || checking ? (
              <div
                className="users"
                role="status"
                aria-label={t("common.loading")}
              >
                {[0, 1, 2].map((i) => (
                  <div key={i} className="utile">
                    <Skeleton className="size-[52px] rounded-full" />
                    <Skeleton className="h-[22px] w-16" />
                  </div>
                ))}
              </div>
            ) : !users.data.data.length ? (
              <EmptyState title={t("login.noUsers")} />
            ) : (
              <ul aria-label={t("login.who")} className="users">
                {users.data.data.map((u) => (
                  <li key={u.id}>
                    <button
                      type="button"
                      className="utile"
                      aria-pressed={user?.id === u.id}
                      onClick={() => pick(u)}
                    >
                      <span className="avatar" aria-hidden>
                        {initials(u.name)}
                      </span>
                      <span>{u.name}</span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
          {staff === "failed" || staff === "locked" ? (
            <Notice
              variant="warning"
              title={t(
                staff === "locked" ? "login.locked" : "login.staffFailed"
              )}
            />
          ) : null}
          {users.isSuccess && !checking && staff !== "disabled" ? (
            <Button
              variant="outline"
              className="btn-44"
              disabled={login.isPending}
              onClick={() => {
                setStaff("checking")
                void startSignIn("till", destination.current).catch(() =>
                  setStaff("failed")
                )
              }}
            >
              {t("login.staff")}
            </Button>
          ) : null}
          <p className="mt-auto text-xs text-muted-foreground">
            {t("login.missing")}
          </p>
        </section>

        <form
          className="till-card strong items-stretch gap-4"
          aria-label={t("login.enterPin")}
          onSubmit={(e) => {
            e.preventDefault()
            submit()
          }}
        >
          <div className="flex items-center gap-3">
            <span className="avatar md" aria-hidden>
              {user ? initials(user.name) : null}
            </span>
            <div className="min-w-0 grow">
              <p className="text-lg font-semibold">
                {user ? user.name : t("login.enterPin")}
              </p>
              <p className="text-[13px] text-muted-foreground">
                {user ? t("login.enterPin") : t("login.pickFirst")}
              </p>
            </div>
            {user ? (
              <Button
                type="button"
                variant="outline"
                className="btn-44"
                onClick={() => pick(null)}
              >
                {t("login.notYou")}
              </Button>
            ) : null}
          </div>
          <div
            className="dots"
            role="img"
            aria-label={t("login.dots", { count: pin.length, total: dots })}
          >
            {Array.from({ length: dots }, (_, i) => (
              <i key={i} className={i < pin.length ? "on" : undefined} />
            ))}
          </div>
          {ended === "expired" ? (
            <Notice variant="info" title={t("login.expired")} />
          ) : null}
          {error ? (
            <Notice variant="error" className="px-3.5 py-2.5" title={error} />
          ) : null}
          <Keypad
            fn="clear"
            keyboard
            disabled={!user || checking}
            onKey={press}
            onEnter={submit}
          />
          <Button
            type="submit"
            className="btn-64 w-full"
            disabled={checking || !user || !pin || login.isPending}
          >
            {t("login.submit")}
          </Button>
        </form>
      </main>
    </div>
  )
}
