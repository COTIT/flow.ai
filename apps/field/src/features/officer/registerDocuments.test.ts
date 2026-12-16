// @vitest-environment node
import { afterEach, expect, test, vi } from 'vitest'
import { prepareDocuments } from './registerDocuments'

afterEach(() => { vi.unstubAllGlobals() })

test('same content is kept once, same names can differ, and PDFs keep their bytes across retries', async () => {
  const pdf = (text: string, name: string) => new File([text], name, { type: 'application/pdf' })
  const a = pdf('one', 'title.pdf')
  const b = pdf('two', 'title.pdf')
  const { files, duplicates } = await prepareDocuments([], [a, b, pdf('one', 'copy.pdf')])
  expect(files.map(f => f.blob)).toEqual([a, b])
  expect(duplicates).toBe(1)
  expect((await prepareDocuments(files, [a])).files.map(f => f.id)).toEqual(files.map(f => f.id))
})

test('resizes camera images before saving a single JPEG and reports an unreadable file separately', async () => {
  const image = { width: 4000, height: 3000, close: vi.fn() }
  const bitmap = vi.fn().mockResolvedValue(image).mockRejectedValueOnce(new Error('bad image'))
  const drawImage = vi.fn()
  const canvas = {
    width: 0, height: 0, getContext: () => ({ drawImage }),
    toDataURL: () => 'data:image/jpeg;base64,' + btoa('resized'),
  }
  vi.stubGlobal('document', { createElement: () => canvas })
  vi.stubGlobal('createImageBitmap', bitmap)
  const photo = (name: string) => new File(['original'], name, { type: 'image/png' })
  const result = await prepareDocuments([], [photo('bad.png'), photo('title.png'), photo('duplicate.png')])
  expect(result.failed).toEqual(['bad.png'])
  expect(drawImage).toHaveBeenCalledWith(image, 0, 0, 1600, 1200)
  expect(result.files).toHaveLength(1)
  expect(result.files[0]).toMatchObject({ name: 'title.jpg', type: 'image/jpeg', size: 7 })
  expect(result.duplicates).toBe(1)
  expect(image.close).toHaveBeenCalledTimes(2)
})
