import { takeSignIn } from '@sayla/api-client/browser'
import { createRouter } from '@tanstack/react-router'
import type { QueryClient } from '@tanstack/react-query'

import { routeTree } from '@/routeTree.gen'

export interface RouterContext {
  queryClient: QueryClient
  takeOfficeCallback?: () => ReturnType<typeof takeSignIn> | undefined
}

export function createAppRouter(queryClient: QueryClient) {
  // Scrub the callback before TanStack starts observing history.replaceState.
  // Otherwise removing the fragment re-enters the login guard during exchange.
  let pending: ReturnType<typeof takeSignIn> | undefined = takeSignIn('field').catch(() => 'anonymous' as const)
  function takeOfficeCallback() {
    const callback = pending
    pending = undefined
    return callback
  }
  return createRouter({
    routeTree,
    context: { queryClient, takeOfficeCallback },
    defaultPreload: 'intent',
  })
}

declare module '@tanstack/react-router' {
  interface Register {
    router: ReturnType<typeof createAppRouter>
  }
}
