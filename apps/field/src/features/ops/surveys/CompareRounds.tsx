import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { CONTROL } from '@/components/controlStyles'
import { Loading } from '@/components/controls'
import { ErrorState } from '@/components/ErrorState'
import { formatTimestamp } from '@/lib/format'
import { localisedField } from '@/lib/names'
import { WorkbookDownload } from '../WorkbookDownload'
import { useSurveyResults, type SurveyListRow, type SurveyQuestion } from './useSurveyAdmin'

export function CompareRounds({ surveys }: { surveys: SurveyListRow[] }) {
  const { t, i18n } = useTranslation()
  const [before, setBefore] = useState('')
  const [after, setAfter] = useState('')
  const rounds = surveys.filter(s => s.status !== 'draft' && s.questions?.some(q => q.kind === 'yes_no'))
  if (rounds.length < 2) return null
  const first = rounds.find(s => s.id === before)
  const second = rounds.find(s => s.id === after)
  const title = (s: SurveyListRow) => localisedField(s, 'title', i18n.resolvedLanguage) +
    ' · ' + formatTimestamp(s.published_at ?? s.created_at) + ' · ' + s.id.slice(-6)
  return <details>
    <summary className="min-h-12 cursor-pointer py-3 font-semibold">{t('extra.compare')}</summary>
    <div className="grid gap-3">
      <p>{t('extra.compareHint')}</p>
      {(['before', 'after'] as const).map((key, i) => <label key={key}>{t('extra.' + key)}
        <select className="block max-w-full" style={CONTROL} value={i ? after : before}
          onChange={e => (i ? setAfter : setBefore)(e.target.value)}>
          <option value="">{t('extra.pick')}</option>
          {rounds.filter(s => s.id !== (i ? before : after)).map(s =>
            <option key={s.id} value={s.id}>{title(s)}</option>)}
        </select>
      </label>)}
      {first && second && <Comparison first={first} second={second} titles={[title(first), title(second)]} />}
    </div>
  </details>
}

function Comparison({ first, second, titles }: { first: SurveyListRow; second: SurveyListRow; titles: string[] }) {
  const { t, i18n } = useTranslation()
  const before = useSurveyResults(first.id)
  const after = useSurveyResults(second.id)
  const failed = before.error ? before : after.error ? after : null
  if (failed?.error) return <ErrorState error={failed.error} onRetry={() => void failed.refetch()} />
  if (!before.data || !after.data) return <Loading />
  const results = [before.data, after.data]
  const matches = first.questions.flatMap(q => {
    if (q.kind !== 'yes_no' || q.show_if) return []
    const same = (other: SurveyQuestion) => other.kind === q.kind && !other.show_if &&
      other.prompt_en === q.prompt_en && other.prompt_sw === q.prompt_sw && other.required === q.required
    const peers = second.questions.filter(same)
    if (peers.length !== 1 || first.questions.filter(same).length !== 1) return []
    const counts = [q, peers[0]].map((question, i) => {
      const rows = results[i].tally.filter(row => row.question_id === question.id)
      return ['true', 'false'].map(value => rows.find(row => row.option_value === value)?.answers ?? 0)
    })
    return [{ prompt: localisedField(q, 'prompt', i18n.resolvedLanguage), counts, id: q.id }]
  })
  if (!matches.length) return <p role="status">{t('extra.noMatch')}</p>
  const labels = [t('extra.before'), t('extra.after')]
  return <>
    {matches.map(m => <div key={m.id} className="wrap-anywhere">
      <h3 className="font-semibold">{m.prompt}</h3>
      {m.counts.map(([yes, no], i) => <p key={i}>{labels[i]} · {t('common.yes')} {yes} · {t('common.no')} {no}</p>)}
    </div>)}
    <WorkbookDownload name="ruaha-comparison" label={t('extra.exportComparison')} rows={() => [
      [t('surveyAdmin.columns.title'), t('surveyAdmin.tally'), t('common.yes'), t('common.no')],
      ...matches.flatMap(m => m.counts.map((counts, i) => [labels[i] + ' · ' + titles[i], m.prompt, ...counts])),
    ]} />
  </>
}
