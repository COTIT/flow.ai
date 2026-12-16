import { compressPhoto } from '@/lib/compressPhoto'
import { newUuid } from '@/lib/ids'
import type { DraftFile } from '@/lib/plotDocuments'

/** Compare actual bytes. Two pictures taken on different phones can share a file name. */
async function duplicate(blob: Blob, files: DraftFile[]) {
  const candidates = files.filter(file => file.size === blob.size)
  if (!candidates.length) return false
  const bytes = new Uint8Array(await blob.arrayBuffer())
  for (const file of candidates) {
    const other = new Uint8Array(await file.blob.arrayBuffer())
    if (bytes.every((value, i) => value === other[i])) return true
  }
  return false
}

export async function prepareDocuments(current: DraftFile[], picked: File[]) {
  const files = [...current]
  const failed: string[] = []
  let duplicates = 0
  for (const file of picked) {
    try {
      let blob: Blob = file
      let name = file.name
      if (file.type.startsWith('image/')) {
        const jpeg = await compressPhoto(file)
        const bytes = Uint8Array.from(atob(jpeg), c => c.charCodeAt(0))
        blob = new Blob([bytes], { type: 'image/jpeg' })
        name = name.replace(/\.[^.]*$/, '') + '.jpg'
      }
      if (await duplicate(blob, files)) {
        duplicates++
        continue
      }
      files.push({ id: newUuid(), name, type: blob.type, size: blob.size, blob })
    } catch {
      failed.push(file.name)
    }
  }
  return { files, failed, duplicates }
}
