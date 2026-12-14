import { useEffect, useRef, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'

import { Button } from '@/components/ui/button'
import { useFarmLocation } from '@/features/officer/useFarmLocation'
import { formatTimestamp } from '@/lib/format'

interface Location { latitude: number; longitude: number }
interface Photo { jpeg: string; captured_at: string; location?: Location }

/** Canvas strips original metadata. Keep small photos small and cap the JPEG at 300 KB. */
async function compressSurveyPhoto(file: File): Promise<string> {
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

function LocationButton({ id, onLocation, onBusy }: { id?: string; onLocation: (coords: Location) => void; onBusy?: (busy: boolean) => void }) {
  const { t } = useTranslation()
  const { status, coords, retry } = useFarmLocation(false)
  const applied = useRef<typeof coords>(null)
  useEffect(() => {
    if (status !== 'acquiring') return
    onBusy?.(true)
    return () => onBusy?.(false)
  }, [onBusy, status])
  useEffect(() => {
    if (coords && applied.current !== coords) {
      applied.current = coords
      onLocation({ latitude: Number(coords.latitude), longitude: Number(coords.longitude) })
    }
  }, [coords, onLocation])
  return (
    <>
      <Button type="button" id={id} variant="secondary" disabled={status === 'acquiring' || status === 'unsupported'} onClick={retry}>
        {t(status === 'acquiring' ? 'surveys.locating' : 'surveys.addLocation')}
      </Button>
      {['denied', 'error', 'unsupported'].includes(status) && <p role="status">{t('surveys.locationFailed')}</p>}
    </>
  )
}

export function SurveyCapture({ id, prompt, value, onChange, photo, onBusy }: {
  id: string
  prompt: ReactNode
  value: string
  onChange: (value: string) => void
  photo: boolean
  onBusy?: (busy: boolean) => void
}) {
  const { t, i18n } = useTranslation()
  const [processing, setProcessing] = useState(false)
  const [failed, setFailed] = useState(false)
  const mounted = useRef(false)
  useEffect(() => {
    mounted.current = true
    return () => { mounted.current = false }
  }, [])
  useEffect(() => {
    if (!processing) return
    onBusy?.(true)
    return () => onBusy?.(false)
  }, [processing, onBusy])
  const saved: Photo | Location | undefined = value ? JSON.parse(value) : undefined
  const image = saved && 'jpeg' in saved ? saved : undefined
  const coords = saved && 'latitude' in saved ? saved : image?.location
  const pickPhoto = async (file: File) => {
    const captured_at = new Date().toISOString()
    setProcessing(true)
    setFailed(false)
    try {
      const jpeg = await compressSurveyPhoto(file)
      if (mounted.current) onChange(JSON.stringify({ jpeg, captured_at }))
    } catch {
      setFailed(true)
    } finally {
      setProcessing(false)
    }
  }
  return (
    <fieldset className="flex min-w-0 flex-col gap-2">
      <legend className="mb-2">{prompt}</legend>
      {photo && (
        <>
          <label htmlFor={id}>{t('surveys.photoHint')}</label>
          <input
            id={id}
            type="file"
            accept="image/*"
            className="min-h-11 w-full"
            disabled={processing}
            aria-busy={processing}
            onChange={(event) => {
              const file = event.target.files?.[0]
              event.target.value = ''
              if (file) void pickPhoto(file)
            }}
          />
          {processing && <p role="status">{t('surveys.compressing')}</p>}
          {failed && <p role="alert">{t('surveys.photoFailed')}</p>}
          {image && (
            <figure>
              <img src={`data:image/jpeg;base64,${image.jpeg}`} alt={t('surveys.photoPreview')} className="max-h-48 max-w-full" />
              <figcaption>{formatTimestamp(image.captured_at, i18n.resolvedLanguage)}</figcaption>
            </figure>
          )}
        </>
      )}
      {coords && <p role="status">{coords.latitude}, {coords.longitude}</p>}
      {!processing && (!photo || image) && (
        <LocationButton
          id={photo ? undefined : id}
          onBusy={onBusy}
          onLocation={(location) => onChange(JSON.stringify(image ? { ...image, location } : location))}
        />
      )}
      {image && coords && (
        <Button type="button" variant="ghost" onClick={() => onChange(JSON.stringify({ ...image, location: undefined }))}>
          {t('surveys.removeLocation')}
        </Button>
      )}
      {value && <Button type="button" variant="ghost" disabled={processing} onClick={() => onChange('')}>{t('surveys.clearCapture')}</Button>}
    </fieldset>
  )
}
