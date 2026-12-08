import { useTranslation } from 'react-i18next'

/**
 * An unsaved write must LOOK unsaved (business-rules §12).
 *
 * Shown whenever a form has reached IndexedDB but not the server. There is
 * deliberately no success toast for a local save — reaching local storage is
 * not a server write.
 *
 * Unsaved is calm: a grey edge and a filled dot, never a success colour.
 * Red is kept for fields that need fixing, and says how many (QA #12) — a red
 * bar on the first keystroke read as a mistake the person had not made.
 */
export function UnsavedDraftBadge({ errors = 0 }: { errors?: number }) {
  const { t } = useTranslation()
  const ink = errors > 0 ? 'var(--flag-ink)' : 'var(--ink-2)'

  return (
    <span
      data-testid="unsaved-draft-badge"
      role={errors > 0 ? 'alert' : undefined}
      className="type-note inline-flex items-center gap-2 px-2.5 py-1 font-medium"
      style={{
        border: `1.5px solid ${errors > 0 ? ink : 'var(--rule-2)'}`,
        borderRadius: 'var(--radius-pill)',
        background: 'var(--paper)',
        color: ink,
      }}
    >
      <span
        data-mark="unsaved"
        aria-hidden
        style={{
          width: 8,
          height: 8,
          borderRadius: 'var(--radius-pill)',
          background: ink,
          flex: 'none',
        }}
      />
      {errors > 0 ? t('draft.needsAttention', { count: errors }) : t('draft.notSubmitted')}
    </span>
  )
}
