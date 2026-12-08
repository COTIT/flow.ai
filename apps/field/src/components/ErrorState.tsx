import { Notice } from '@verzo/ui/components/notice'
import { useTranslation } from 'react-i18next'

import { useReportBug } from '@/components/bugReportContext'
import { apiStatus, isNoAnswer } from '@/lib/apiError'
import { errorText } from '@/lib/errors'

/**
 * Something actually failed or was refused — as opposed to returning nothing. The shared
 * Notice: an error (role="alert") or, for a refusal, a warning; the retry is its action.
 *
 * Error contract §9: the Postgres messages in this schema are written to be
 * read by humans, and they are surfaced VERBATIM —
 * `over-commitment: 4100.00 kg available, ...` names the numbers the user
 * needs, and no rewriting improves it. Which is also why the message is set to
 * wrap and never to clip: that sentence runs to two lines on a phone, and every
 * figure in it is load-bearing.
 *
 * `humanizeDbError` is what decides. Its default IS verbatim; it replaces only
 * what it recognises as machine noise — a constraint identifier, a uuid parse
 * failure, an overflow, a JS exception. Those were reaching users as copy
 * (QA #4, #20, #25), which is not what §9 asks for and never was.
 */
export function ErrorState({ error, onRetry }: { error: unknown; onRetry?: () => void }) {
  const { t } = useTranslation()
  // A 4xx is the API answering no with its reason (four eyes, a limit, a rule): a refusal to act
  // on, said politely as a warning. Only no answer or a server failure is "Something went wrong".
  const status = apiStatus(error)
  const refused = status !== undefined && status >= 400 && status < 500
  // No answer at all, or the browser says it has no network (a screen's code failing to load too).
  const offline = isNoAnswer(error) || navigator.onLine === false
  const report = useReportBug()

  return (
    <div data-testid="error-state">
      <Notice
        variant={refused ? 'warning' : 'error'}
        title={t(offline ? 'error.offlineTitle' : refused ? 'error.refusedTitle' : 'error.title')}
        action={
          (onRetry || (report && !offline)) && (
            <div className="flex flex-wrap items-center gap-3">
              {onRetry && (
                <button
                  type="button"
                  data-testid="error-retry"
                  onClick={onRetry}
                  className="inline-flex w-fit items-center px-3.5 font-medium"
                  style={{
                    minHeight: 40,
                    border: '1px solid var(--rule-2)',
                    borderRadius: 'var(--radius-control)',
                    background: 'var(--paper)',
                    color: 'var(--ink)',
                    fontSize: 14,
                  }}
                >
                  {t('error.retry')}
                </button>
              )}
              {/* A report cannot be sent offline, so it is offered only when one could go. */}
              {report && !offline && (
                <button
                  type="button"
                  data-bug-report
                  data-testid="error-report"
                  onClick={report}
                  className="font-medium underline underline-offset-4"
                  style={{ fontSize: 14, color: 'var(--ink-2)', minHeight: 40 }}
                >
                  {t('bugReport.reportThis')}
                </button>
              )}
            </div>
          )
        }
      >
        <p style={{ fontVariantNumeric: 'tabular-nums', textWrap: 'pretty' }}>{errorText(error, t)}</p>
      </Notice>
    </div>
  )
}
