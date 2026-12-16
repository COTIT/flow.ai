import { createFileRoute, redirect } from '@tanstack/react-router'

import { browserEnabled, startSignIn, takeReturnPath } from '@sayla/api-client/browser'
import { sessionStore } from '@sayla/api-client/session'
import { authBrowserExchange } from '@sayla/api-client/endpoints/auth'
import { Loading } from '@/components/controls'
import { LoginScreen } from '@/app/LoginScreen'
import { resolveLanding, safeRedirect } from '@/app/membership'
import { ensureSession, sessionQuery } from '@/app/session'

export const Route = createFileRoute('/(auth)/login')({
  // Genuinely optional, so `navigate({ to: '/login' })` needs no search
  // object. A required-but-undefined property would force every caller to
  // pass one.
  validateSearch: (search: Record<string, unknown>): { redirect?: string } =>
    typeof search.redirect === 'string' ? { redirect: search.redirect } : {},
  /**
   * QA #26. `/login` rendered the sign-in form AND the header's "Sign out"
   * button for a user who was already signed in — one route showing two
   * mutually exclusive states. `resolveLanding` already does this everywhere
   * else.
   */
  beforeLoad: async ({ context, search, preload }) => {
    let session = await ensureSession(context.queryClient)
    if (!session && !preload && browserEnabled('field') && navigator.onLine) {
      const grant = await context.takeOfficeCallback?.()
      if (grant === 'anonymous') return
      if (!grant) {
        try {
          await startSignIn('field', safeRedirect(search.redirect) ?? '/')
          // Location.replace returns before Office takes over the document.
          return { leavingForOffice: true }
        } catch {
          // Blocked storage or unavailable Web Crypto must not block phone login.
          return
        }
      }
      try {
        const { data } = await authBrowserExchange({ client: 'field', ...grant })
        sessionStore.getState().signIn(data)
        session = await context.queryClient.fetchQuery(sessionQuery)
      } catch {
        // Farm phone and Google login remain available during a failed Office handoff.
        return
      }
      const next = safeRedirect(takeReturnPath() ?? undefined)
      if (session && next && next !== '/') throw redirect({ href: next })
    }
    if (!session) return

    // A signed-in user arriving with ?redirect= was sent here by a guard and
    // then signed in elsewhere; honour where they were going.
    const requested = safeRedirect(search.redirect)
    throw redirect(
      requested ? { href: requested } : { to: resolveLanding(session.memberships).to },
    )
  },
  component: function LoginRoute() {
    const context = Route.useRouteContext()
    return 'leavingForOffice' in context && context.leavingForOffice
      ? <div role="status" className="p-4"><Loading testId="office-handoff" /></div>
      : <LoginScreen />
  },
})
