import { useEffect, useRef } from 'react'
import { useTranslation } from 'react-i18next'

import { useSession } from '@/app/session'
import { isSupportedLanguage } from '@/i18n'

/**
 * Adopts the account's stored locale once per user, not on every render: doing it unconditionally
 * would fight the user every time they picked a language. The shell calls it too, because the
 * switch itself now lives inside the account menu and is mounted only while that is open.
 */
export function useApplyStoredLocale() {
  const { i18n } = useTranslation()
  const { data: session } = useSession()
  const storedLocale = session?.appUser?.locale
  const appliedFor = useRef<string | null>(null)

  useEffect(() => {
    const userId = session?.appUser?.id ?? null
    if (!userId || !storedLocale) return
    if (appliedFor.current === userId) return
    appliedFor.current = userId
    if (isSupportedLanguage(storedLocale) && storedLocale !== i18n.resolvedLanguage) {
      void i18n.changeLanguage(storedLocale)
    }
  }, [session?.appUser?.id, storedLocale, i18n])
}
