// @vitest-environment node
import { expect, test } from 'vitest'
import { seal, unseal } from '@/lib/offlineStorage'

const makeKey = () => crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt'])

test('encrypted values and documents are bound to their account key and record name', async () => {
  const key = await makeKey()
  const value = { name: 'Private', files: [{ blob: new Blob(['title deed'], { type: 'application/pdf' }) }] }
  const saved = await seal(key, 'registration-1', value)
  expect(JSON.stringify(saved)).not.toContain('Private')
  const restored = await unseal(key, 'registration-1', saved) as typeof value
  expect(restored.name).toBe(value.name)
  expect(restored.files[0].blob.type).toBe('application/pdf')
  expect(await restored.files[0].blob.text()).toBe('title deed')
  await expect(unseal(key, 'registration-2', saved)).rejects.toThrow()
  await expect(unseal(await makeKey(), 'registration-1', saved)).rejects.toThrow()
  new Uint8Array(saved.files[0].data)[0] ^= 1
  await expect(unseal(key, 'registration-1', saved)).rejects.toThrow()
})
