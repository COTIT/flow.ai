/** Canvas strips original metadata. Keep small photos small and cap the JPEG at 300 KB. */
export async function compressPhoto(file: File): Promise<string> {
  const image = await createImageBitmap(file)
  try {
    const canvas = document.createElement('canvas')
    const scale = Math.min(1, 1600 / Math.max(image.width, image.height))
    const context = canvas.getContext('2d')
    if (!context) throw new Error('Image processing unavailable')
    for (const size of [1, 0.75, 0.5, 0.35]) {
      canvas.width = Math.max(1, Math.round(image.width * scale * size))
      canvas.height = Math.max(1, Math.round(image.height * scale * size))
      context.drawImage(image, 0, 0, canvas.width, canvas.height)
      const data = canvas.toDataURL('image/jpeg', 0.82)
      const prefix = 'data:image/jpeg;base64,'
      if (data.startsWith(prefix) && data.length <= 400_000 + prefix.length) return data.slice(prefix.length)
    }
    throw new Error('Image too large')
  } finally {
    image.close()
  }
}
