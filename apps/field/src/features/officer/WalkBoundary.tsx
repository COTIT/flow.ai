import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { formatArea } from '@/lib/format'
import { measure, type Point } from './boundary'

export function WalkBoundary({ saved, onChange, onWalking }: { onWalking: (walking: boolean) => void; saved?: Point[]; onChange: (points: Point[], ha: number) => void }) {
  const { t } = useTranslation()
  const [walking, setActive] = useState(false)
  function setWalking(active: boolean) { setActive(active); onWalking(active) }
  const [track, setTrack] = useState<Point[]>([])
  const [issue, setIssue] = useState('')
  const full = track.length >= 500
  useEffect(() => {
    if (!walking || full) return
    const gps = navigator.geolocation
    if (!gps?.watchPosition) return
    let live = true
    const id = gps.watchPosition(({ coords }) => {
      if (!live) return
      if (!Number.isFinite(coords.accuracy) || coords.accuracy > 15) {
        setIssue('register.weakGps')
        return
      }
      setIssue('')
      const point: Point = [coords.latitude, coords.longitude]
      setTrack(old => {
        const last = old.at(-1)
        if (old.length >= 500 || (last && Math.hypot(last[0]-point[0], last[1]-point[1]) < 0.000045)) return old
        return [...old, point]
      })
    }, () => { if (live) setIssue('register.weakGps') }, { enableHighAccuracy: true, maximumAge: 0, timeout: 20000 })
    return () => { live = false; gps.clearWatch(id) }
  }, [walking, full])
  const points = walking ? track : saved ?? []
  const { xy, ha } = measure(points)
  const xs = xy.map(([x]) => x), ys = xy.map(([,y]) => -y)
  const minX = Math.min(...xs), minY = Math.min(...ys)
  const scale = 150 / Math.max(1, Math.max(...xs)-minX, Math.max(...ys)-minY)
  return (
    <div className="flex flex-col items-start gap-2">
      {points.length > 0 && (
        <>
          <svg width="160" height="160" viewBox="0 0 160 160" aria-label={t('register.walk')} role="img">
            <polygon points={xs.map((x,i) => [5+(x-minX)*scale,5+(ys[i]-minY)*scale].join(',')).join(' ')} stroke="currentColor" fill="currentColor" fillOpacity=".15" strokeWidth="2" />
          </svg>
          <span role="status">{t('register.walkPoints', { n: points.length })} · {ha ? formatArea(ha, 'acre') : t('register.walkMore')}</span>
        </>
      )}
      {walking ? <>
        <span className="type-note">{t(full ? 'register.walkLimit' : 'register.walkHelp')}</span>
        {issue && <span role="status">{t(issue)}</span>}
        <Button type="button" disabled={!ha} onClick={() => { onChange(track, ha); setWalking(false) }}>{t('register.useArea')}</Button>
        <Button type="button" variant="secondary" onClick={() => { setIssue(''); setWalking(false) }}>{t('register.cancelWalk')}</Button>
      </> : <>
        <Button type="button" variant="secondary" onClick={() => {
          if (!navigator.geolocation?.watchPosition) { setIssue('register.weakGps'); return }
          setTrack([]); setIssue(''); setWalking(true)
        }}>{t('register.walk')}</Button>
        {issue && <span role="status">{t(issue)}</span>}
        {saved?.length ? <Button type="button" variant="secondary" onClick={() => onChange([],0)}>{t('register.clearWalk')}</Button> : null}
      </>}
    </div>
  )
}
