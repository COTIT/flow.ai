import { useEffect, useEffectEvent, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { farmLoginsGoogleChallenge, farmLoginsGoogleLogin } from '@sayla/api-client/endpoints/farm-logins'
import type { FarmSession } from '@sayla/api-client/model'

import { Button } from '@/components/ui/button'
import { apiStatus } from '@/lib/apiError'

type GoogleIdentity = {
  initialize(options: { client_id: string; nonce: string; callback: (answer: { credential: string }) => void }): void
  renderButton(element: HTMLElement, options: { locale: string; size: 'large'; width: number }): void
}

function identity() {
  return (window as Window & { google?: { accounts?: { id?: GoogleIdentity } } }).google?.accounts?.id
}

let loading: Promise<GoogleIdentity> | undefined
function loadGoogle() {
  const loaded = identity()
  if (loaded) return Promise.resolve(loaded)
  loading ??= new Promise<GoogleIdentity>((resolve, reject) => {
    const script = document.createElement('script')
    script.src = 'https://accounts.google.com/gsi/client'
    script.async = true
    script.onload = () => {
      const google = identity()
      if (google) resolve(google)
      else reject()
    }
    script.onerror = () => reject()
    document.head.append(script)
  }).catch((cause) => {
    loading = undefined
    throw cause
  })
  return loading
}

/** Staff only. GIS renders its own button. No One Tap or automatic account selection. */
export function GoogleLogin({ clientId, onSuccess }: {
  clientId: string
  onSuccess: (session: FarmSession) => Promise<void>
}) {
  const { t, i18n } = useTranslation()
  const button = useRef<HTMLDivElement>(null)
  const complete = useEffectEvent(onSuccess)
  const [attempt, setAttempt] = useState(0)
  const [error, setError] = useState<'login.googleDenied' | 'login.googleUnavailable' | null>(null)
  const [pending, setPending] = useState(false)
  const locale = i18n.resolvedLanguage ?? 'en'

  useEffect(() => {
    const element = button.current!
    let active = true
    let submitted = false
    async function exchange({ credential }: { credential: string }) {
      if (!active || submitted) return
      submitted = true
      setPending(true)
      try {
        const { data } = await farmLoginsGoogleLogin({ credential })
        if (active) await complete(data)
      } catch (cause) {
        if (active) setError(apiStatus(cause) === 401 ? 'login.googleDenied' : 'login.googleUnavailable')
      } finally {
        if (active) setPending(false)
      }
    }
    async function prepare() {
      const google = await loadGoogle()
      if (!active) return
      const { data } = await farmLoginsGoogleChallenge()
      if (!active) return
      google.initialize({ client_id: clientId, nonce: data.nonce, callback: exchange })
      google.renderButton(element, { locale, size: 'large', width: Math.min(element.clientWidth, 400) })
    }
    void prepare().catch(() => {
      if (active) setError('login.googleUnavailable')
    })
    return () => {
      active = false
      element.replaceChildren()
    }
  }, [clientId, locale, attempt])

  return (
    <div className="flex min-w-0 flex-col gap-2" data-testid="google-login">
      <p className="type-note text-center">{t('login.googleStaff')}</p>
      <div ref={button} hidden={!!error || pending} />
      {pending && <p role="status">{t('login.submitting')}</p>}
      {error && (
        <>
          <p role="alert" className="type-note" style={{ color: 'var(--flag-ink)' }}>{t(error)}</p>
          <Button type="button" variant="secondary" onClick={() => { setError(null); setAttempt((n) => n + 1) }}>
            {t('error.retry')}
          </Button>
        </>
      )}
    </div>
  )
}
