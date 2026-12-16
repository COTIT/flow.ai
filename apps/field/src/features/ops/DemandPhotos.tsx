import { useRef, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { farmMarketDemandPhotos, farmMarketDemandAddPhoto } from '@sayla/api-client/endpoints/farm-market'
import { workspaceId } from '@/app/workspace'
import { compressPhoto } from '@/lib/compressPhoto'
import { newUuid } from '@/lib/ids'
import { ErrorState } from '@/components/ErrorState'
import { Loading } from '@/components/controls'
import { BUTTON_PRIMARY, CONTROL } from '@/components/controlStyles'
import { formatTimestamp } from '@/lib/format'

export function DemandPhotos({ id, editable }: { id: string; editable: boolean }) {
  const [expanded, setExpanded] = useState(false)
  const { t } = useTranslation()
  return <details onToggle={e => setExpanded(e.currentTarget.open)}>
    <summary className="min-h-11 cursor-pointer">{t('extra.photos')}</summary>
    {expanded && <Photos key={id} id={id} editable={editable} />}
  </details>
}

function Photos({ id, editable }: { id: string; editable: boolean }) {
  const { t } = useTranslation()
  const workspace = workspaceId()
  const key = ['demandPhotos', workspace, id]
  const client = useQueryClient()
  const photos = useQuery({
    queryKey: key, gcTime: 0,
    queryFn: async () => (await farmMarketDemandPhotos(workspace, id)).data.photos,
  })
  const [caption, setCaption] = useState('')
  const [jpeg, setJpeg] = useState('')
  const [busy, setBusy] = useState(false)
  const [bad, setBad] = useState(false)
  const input = useRef<HTMLInputElement>(null)
  const [reference, setReference] = useState(newUuid)
  const upload = useMutation({
    mutationFn: () => farmMarketDemandAddPhoto(workspace, id, { id: reference, caption: caption.trim(), jpeg }),
    onSuccess: async () => {
      setJpeg('')
      setCaption('')
      setReference(newUuid())
      if (input.current) input.current.value = ''
      await client.invalidateQueries({ queryKey: key })
    },
  })
  if (photos.error) return <ErrorState error={photos.error} onRetry={() => void photos.refetch()} />
  if (!photos.data) return <Loading />
  return <div className="grid gap-3">
    {photos.data.map(({id, jpeg, caption, created_at}) => <figure key={id}>
      <img alt={caption} src={'data:image/jpeg;base64,' + jpeg} className="max-h-64 max-w-full" />
      <figcaption className="wrap-anywhere">{caption} · {formatTimestamp(created_at)}</figcaption>
    </figure>)}
    {!photos.data.length && <p>{t('extra.noPhotos')}</p>}
    {editable && photos.data.length < 3 && <form className="grid gap-3" onSubmit={e => {
      e.preventDefault()
      if (!busy && !upload.isPending && jpeg && caption.trim()) upload.mutate()
    }}>
      <p>{t('extra.photoHint')}</p>
      <label>{t('extra.image')} <input type="file" accept="image/*" className="max-w-full" ref={input}
        disabled={busy || upload.isPending} onChange={async e => {
          const file = e.target.files?.[0]
          setJpeg('')
          setBad(false)
          setReference(newUuid())
          if (!file) return
          setBusy(true)
          try { setJpeg(await compressPhoto(file)) }
          catch { setBad(true); if (input.current) input.current.value = '' }
          finally { setBusy(false) }
        }} /></label>
      {bad && <p role="alert">{t('extra.badImage')}</p>}
      {busy && <Loading />}
      {jpeg && <img className="max-h-40 max-w-full" alt={t('extra.image')} src={'data:image/jpeg;base64,' + jpeg} />}
      <label>{t('extra.caption')} <input style={CONTROL} className="max-w-full" value={caption} required maxLength={200}
        disabled={upload.isPending} onChange={e => setCaption(e.target.value)} /></label>
      <button style={BUTTON_PRIMARY} disabled={busy || upload.isPending || !jpeg || !caption.trim()}>{t('extra.upload')}</button>
      {upload.error && <ErrorState error={upload.error} />}
    </form>}
  </div>
}
