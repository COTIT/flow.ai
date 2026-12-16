import { useState } from 'react'
import { BUTTON_SECONDARY } from '@/components/controlStyles'
import { ErrorState } from '@/components/ErrorState'
import { workbook, type Rows } from './workbook'

export function WorkbookDownload({ rows, name, label }: { rows: () => Rows; name: string; label: string }) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>()
  async function download() {
    setBusy(true)
    setError(undefined)
    try {
      const data = await workbook(rows(), name)
      const link = document.createElement('a')
      link.href = URL.createObjectURL(new Blob([data], {
        type: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
      }))
      link.download = name + '.xlsx'
      try { link.click() } finally { setTimeout(() => URL.revokeObjectURL(link.href), 1000) }
    } catch (cause) {
      setError(cause)
    } finally {
      setBusy(false)
    }
  }
  return <>
    <button type="button" style={BUTTON_SECONDARY} disabled={busy} aria-busy={busy} onClick={download}>{label}</button>
    {!!error && <ErrorState error={error} onRetry={download} />}
  </>
}
