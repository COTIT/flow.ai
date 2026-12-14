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
import { authBrowserExchange } from "@sayla/api-client/endpoints/auth"
import { sessionStore } from "@sayla/api-client/session"
import { useLogin, useSession } from "@sayla/api-client/auth"
import { LocaleSwitcher } from "@sayla/i18n/locale-switcher"
import { LoginForm } from "@sayla/ui/components/login-form"
import { Wordmark } from "@/components/frame/preferences"
import { Notice } from "@sayla/ui/components/notice"
import { ThemeToggle } from "@sayla/ui/components/theme-toggle"
import { takeLoginFocus } from "@/lib/login-focus"
import { safeNext } from "@/lib/next-path"

export default function LoginPage() {
  const t = useTranslations()
  const router = useRouter()
  const login = useLogin()
  const token = useSession((s) => s.token)
  const expired = useSession((s) => s.expired)
  const hydrated = useSession((s) => s.hydrated)
  const started = React.useRef(false)
  const [failed, setFailed] = React.useState(false)
  const destination = React.useRef<string | null>(null)
  React.useEffect(() => {
    if (!hydrated || token || started.current || !browserEnabled("flow")) return
    started.current = true
    const next = safeNext(
      new URLSearchParams(location.search).get("next"),
      location.origin
    )
    void (async () => {
      const grant = await takeSignIn("flow")
      if (!grant) {
        await startSignIn("flow", next)
        return
      }
      if (grant === "anonymous") {
        setFailed(true)
        return
      }
      const { data } = await authBrowserExchange({ client: "flow", ...grant })
      destination.current = takeReturnPath()
      sessionStore.getState().signIn(data)
    })().catch(() => setFailed(true))
  }, [hydrated, token])

  React.useEffect(() => {
    if (token)
      router.replace(
        safeNext(
          destination.current ??
            new URLSearchParams(window.location.search).get("next"),
          window.location.origin
        )
      )
  }, [token, router])

  const status = login.error?.response?.status
  const error = !login.error
    ? null
    : status === 401
      ? t("auth.invalidLogin")
      : status === 429
        ? t("auth.tooManyAttempts")
        : status === 422
          ? t("auth.invalidInput")
          : t("flow.error")

  // Sent here by Flow (logout, expiry, Back while logged out): the focused control is gone, so
  // focus starts at this page's heading instead of <body>.
  const main = React.useRef<HTMLElement>(null)
  React.useEffect(() => {
    const heading = main.current?.querySelector<HTMLElement>("h1")
    if (!heading || !takeLoginFocus()) return
    heading.tabIndex = -1
    heading.focus({ preventScroll: true })
  }, [])

  if (hydrated && browserEnabled("flow"))
    return (
      <main className="grid min-h-svh place-items-center">
        {failed ? (
          <a href="/login" className="p-4 underline">
            {t("common.error")}
          </a>
        ) : (
          <p role="status">{t("common.loading")}</p>
        )}
      </main>
    )
  return (
    <main
      ref={main}
      className="flex min-h-svh flex-col items-center justify-center gap-6 p-6 max-md:p-4"
    >
      <div
        className="flex w-[min(440px,100%)] flex-col gap-5 rounded-[20px] glass-strong p-8 max-md:p-6"
        aria-busy={login.isPending}
      >
        <Wordmark />
        <div className="gold-rule w-12" />
        <p className="text-[13px] text-muted-foreground">
          {t("flow.loginSubtitle")}
        </p>
        {expired ? <Notice title={t("flow.sessionEnded")} /> : null}
        <LoginForm
          className="max-w-none"
          labels={{
            title: t("auth.title"),
            email: t("auth.email"),
            password: t("auth.password"),
            submit: t("auth.submit"),
          }}
          pending={login.isPending}
          error={error}
          onSubmit={(data) => login.mutate({ data })}
        />
      </div>
      <div className="flex items-center gap-2">
        <LocaleSwitcher />
        <ThemeToggle label={t("common.theme")} />
      </div>
    </main>
  )
}
