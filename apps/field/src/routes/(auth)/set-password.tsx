import { createFileRoute, redirect } from '@tanstack/react-router'

import { SetPasswordScreen } from '@/app/SetPasswordScreen'
import { resolveLanding } from '@/app/membership'
import { ensureSession, passwordChangeRequired } from '@/app/session'

export const Route = createFileRoute('/(auth)/set-password')({
  // The API accepts voluntary changes only for phone-only accounts.
  beforeLoad: async ({ context, location }) => {
    const session = await ensureSession(context.queryClient)
    if (!session) {
      throw redirect({ to: '/login', search: { redirect: location.href } })
    }
    if (session.email !== null && !passwordChangeRequired(session)) {
      throw redirect({ to: resolveLanding(session.memberships).to })
    }
    return { voluntary: !passwordChangeRequired(session) }
  },
  component: function PasswordRoute() {
    const { voluntary } = Route.useRouteContext()
    return <SetPasswordScreen voluntary={voluntary} />
  },
})
