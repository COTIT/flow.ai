import { ensureSession } from '@/app/session'
import { createFileRoute, redirect } from '@tanstack/react-router'

import { SupplyLinksScreen } from '@/features/ops/supply/SupplyLinksScreen'

export const Route = createFileRoute('/_ops/ops/supply-links')({
  beforeLoad: async ({ context }) => {
    const session = await ensureSession(context.queryClient)
    if (!session?.memberships.some(m => m.canManageSupplyLinks && !m.revoked_at)) throw redirect({ to: '/ops' })
  },
  component: SupplyLinksScreen,
})
