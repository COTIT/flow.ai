import { useTranslation } from 'react-i18next'
import { useOnline } from '@/lib/useOnline'
import { useReportBug } from '@/components/bugReportContext'

export function ReportProblem() {
  const report = useReportBug()
  const { t } = useTranslation()
  const online = useOnline()
  if (!report || !online) return null
  return (
    <button type="button" data-bug-report className="type-note min-h-11 self-start underline underline-offset-4" onClick={report}>
      {t('bugReport.reportThis')}
    </button>
  )
}
