import { watchBrowserSession } from '@sayla/api-client/browser'
import { sessionStore } from '@sayla/api-client/session'
import { QueryClientProvider } from '@tanstack/react-query'
import { RouterProvider } from '@tanstack/react-router'

import { queryClient } from '@/app/queryClient'
import { createAppRouter } from '@/app/router'
import { returnToSignInWhenExpired } from '@/app/sessionExpiry'
import { installBugTrail } from '@/lib/bugTrail'
import '@/i18n'

const router = createAppRouter(queryClient)
installBugTrail(router)
watchBrowserSession(() => sessionStore.getState().token, () => sessionStore.getState().signOut('expired'))
returnToSignInWhenExpired(queryClient, { navigate: (to) => router.navigate(to), href: () => router.state.location.href })

export function AppProviders() {
  return (
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router} />
    </QueryClientProvider>
  )
}
