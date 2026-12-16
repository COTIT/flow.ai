// @vitest-environment-options {"url":"https://app.ruahaenergy.com/login"}
import { QueryClient } from '@tanstack/react-query'
import { expect, test, vi } from 'vitest'
import * as browser from '@sayla/api-client/browser'

import { createAppRouter } from './router'

test.each([true, false])('the router starts with a clean URL and one Office callback (signed in: %s)', async (signedIn) => {
  const state = 'b'.repeat(64)
  const verifier = 'c'.repeat(64)
  const code = 'a'.repeat(64)
  sessionStorage.setItem('sayla.authorization', JSON.stringify({ client: 'field', state, verifier, next: '/' }))
  history.replaceState(null, '', '/login#state=' + state + (signedIn ? '&code=' + code : '&anonymous=1'))
  const router = createAppRouter(new QueryClient())
  try {
    // Clearing the fragment after the router subscribes triggers a second login navigation.
    expect(router.history.location.href).toBe('/login')
    expect(location.hash).toBe('')
    const take = router.options.context.takeOfficeCallback
    expect(await take?.()).toEqual(signedIn ? { code, verifier } : 'anonymous')
    expect(take?.()).toBeUndefined()
    expect(sessionStorage.getItem('sayla.authorization')).toBeNull()
  } finally {
    router.history.destroy()
    sessionStorage.clear()
  }
})

test.each([true, false])('login waits only for a successful Office handoff (storage blocked: %s)', async blocked => {
  history.replaceState(null, '', '/login')
  const start = vi.spyOn(browser, 'startSignIn')
  if (blocked) start.mockRejectedValue(new DOMException('Storage blocked', 'SecurityError'))
  else start.mockResolvedValue(undefined)
  const client = new QueryClient()
  const router = createAppRouter(client)
  try {
    await router.load()
    expect(start).toHaveBeenCalledWith('field', '/')
    const match = router.state.matches.at(-1)
    expect(match?.status).toBe('success')
    expect(match?.context).toMatchObject(blocked ? {} : { leavingForOffice: true })
    if (blocked) expect(match?.context).not.toHaveProperty('leavingForOffice')
  } finally {
    start.mockRestore()
    router.history.destroy()
    client.clear()
  }
})
