import { ReportProblem } from '@/components/ReportProblem'
import { cloneElement, isValidElement, type ReactNode } from 'react'

import { BangMark } from '@/components/marks'

/**
 * A label above its control, an optional hint, and the field's error under it
 * — the ops create-form idiom, shared by Demand, Villages and the catalogue.
 */
export function FormField({
  label,
  id,
  hint,
  error,
  errorTestId,
  children,
}: {
  label: string
  id: string
  hint?: string
  error?: string
  errorTestId?: string
  children: ReactNode
}) {
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      <label
        className="block"
        htmlFor={id}
        style={{ fontSize: 13, fontWeight: 600, color: 'var(--ink-2)' }}
      >
        {label}
      </label>
      {isValidElement<{ 'aria-describedby'?: string; 'aria-invalid'?: boolean }>(children) && typeof children.type === 'string'
        ? cloneElement(children, {
            'aria-invalid': error ? true : children.props['aria-invalid'],
            'aria-describedby': [children.props['aria-describedby'], hint && `${id}-hint`, error && `${id}-error`].filter(Boolean).join(' ') || undefined,
          })
        : children}
      {hint && (
        <p id={`${id}-hint`} className="type-note" style={{ color: 'var(--ink-3)', textWrap: 'pretty' }}>
          {hint}
        </p>
      )}
      {error && (
        <p
          id={`${id}-error`} role="alert"
          data-testid={errorTestId}
          className="flex items-start gap-[7px] font-medium"
          style={{ fontSize: 13, color: 'var(--flag-ink)' }}
        >
          <BangMark />
          {error}
        </p>
      )}
      {error && <ReportProblem />}
    </div>
  )
}
