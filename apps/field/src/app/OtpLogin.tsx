import { useEffect, useRef, useState, type FormEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { farmLoginsRequestOtp, farmLoginsVerifyOtp } from '@verzo/api-client/endpoints/farm-logins'
import type { FarmSession } from '@verzo/api-client/model'

import { CONTROL_FIELD } from '@/components/controlStyles'
import { Button } from '@/components/ui/button'
import { apiStatus } from '@/lib/apiError'
import { normalizePhone } from '@/lib/phone'

export function OtpLogin({ onSuccess }: { onSuccess: (session: FarmSession) => Promise<void> }) {
  const { t } = useTranslation()
  const [step, setStep] = useState<'closed' | 'phone' | 'code'>('closed')
  const [phone, setPhone] = useState('')
  const [code, setCode] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const sending = useRef(false)
  const input = useRef<HTMLInputElement>(null)
  const trigger = useRef<HTMLButtonElement>(null)
  const opened = useRef(false)
  useEffect(() => {
    if (step !== 'closed') {
      opened.current = true
      input.current?.focus()
    } else if (opened.current) {
      trigger.current?.focus()
    }
  }, [step])

  const submit = async (event: FormEvent) => {
    event.preventDefault()
    if (sending.current) return
    const mobile = normalizePhone(phone)
    if (!mobile) return setError('otp.invalidPhone')
    if (step === 'code' && !/^\d{6}$/.test(code)) return setError('otp.invalidCode')
    setError('')
    sending.current = true
    setBusy(true)
    try {
      if (step === 'phone') {
        await farmLoginsRequestOtp({ phone: mobile })
        setStep('code')
      } else {
        const result = await farmLoginsVerifyOtp({ phone: mobile, code })
        setCode('')
        await onSuccess(result.data)
      }
    } catch (cause) {
      const status = apiStatus(cause)
      setError(status === 401 ? 'otp.invalidCode' : status === 429 ? 'login.lockedOut' : status == null ? 'login.network' : 'login.unexpected')
    } finally {
      setBusy(false)
      sending.current = false
    }
  }

  if (step === 'closed') {
    return <Button ref={trigger} type="button" variant="secondary" onClick={() => setStep('phone')}>{t('otp.open')}</Button>
  }
  return (
    <form className="flex flex-col gap-3" onSubmit={submit} aria-label={t('otp.open')} noValidate>
      {step === 'phone' ? (
        <>
          <label htmlFor="otp-phone">{t('otp.phone')}</label>
          <input
            ref={input} id="otp-phone" type="tel" autoComplete="tel" value={phone} style={CONTROL_FIELD}
            aria-invalid={Boolean(error)} aria-describedby={error ? 'otp-error' : undefined}
            onChange={(event) => { setPhone(event.target.value); setError('') }} disabled={busy}
          />
        </>
      ) : (
        <>
          <p id="otp-hint" role="status">{t('otp.hint')}</p>
          <label htmlFor="otp-code">{t('otp.code')}</label>
          <input
            ref={input} id="otp-code" type="text" inputMode="numeric" autoComplete="one-time-code" value={code}
            style={CONTROL_FIELD} aria-invalid={Boolean(error)} aria-describedby={error ? 'otp-hint otp-error' : 'otp-hint'}
            onChange={(event) => { setCode(event.target.value.trim()); setError('') }} disabled={busy}
          />
          <Button type="button" variant="ghost" disabled={busy} onClick={() => { setStep('phone'); setCode(''); setError('') }}>
            {t('otp.retry')}
          </Button>
        </>
      )}
      {error && <p role="alert" id="otp-error">{t(error)}</p>}
      <Button type="submit" disabled={busy} variant="primary">{t(step === 'phone' ? 'otp.send' : 'login.submit')}</Button>
      <Button type="button" disabled={busy} variant="ghost" onClick={() => { setStep('closed'); setCode(''); setError('') }}>
        {t('common.close')}
      </Button>
    </form>
  )
}
