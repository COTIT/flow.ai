import { render, screen } from '@testing-library/react'
import { describe, expect, test } from 'vitest'

import { FormDraftStatus } from '@/components/FormDraftStatus'
import { UnsavedDraftBadge } from '@/components/UnsavedDraftBadge'
import '@/i18n'

/**
 * An unsaved write must LOOK unsaved (business-rules §12) — but typing is not
 * an error. QA #12: a red "Not yet submitted" bar appeared on the first
 * keystroke and read as a mistake. Unsaved is calm grey with a filled dot;
 * red is kept for fields that really need fixing, and says how many.
 */
describe('UnsavedDraftBadge', () => {
  test('says the work is not saved yet, calmly', () => {
    render(<UnsavedDraftBadge />)
    const badge = screen.getByTestId('unsaved-draft-badge')
    expect(badge).toHaveTextContent('Not saved yet')

    const style = badge.getAttribute('style') ?? ''
    expect(style, 'solid ground, readable text').not.toMatch(/gradient|hatch/)
    expect(style, 'not an error').not.toMatch(/var\(--flag-ink\)/)
    expect(style).not.toMatch(/var\(--accent\)|var\(--green/)
  })

  test('it carries a mark, not only a colour', () => {
    render(<UnsavedDraftBadge />)
    expect(screen.getByTestId('unsaved-draft-badge').querySelector('[data-mark="unsaved"]')).not.toBeNull()
  })

  test('red only for fields that need fixing, with how many', () => {
    render(<UnsavedDraftBadge errors={1} />)
    const badge = screen.getByTestId('unsaved-draft-badge')
    expect(badge).toHaveTextContent('1 field needs attention')
    expect(badge.getAttribute('style') ?? '').toMatch(/var\(--flag-ink\)/)
  })

  test('counts more than one', () => {
    render(<UnsavedDraftBadge errors={3} />)
    expect(screen.getByTestId('unsaved-draft-badge')).toHaveTextContent('3 fields need attention')
  })
})

describe('FormDraftStatus', () => {
  // The row is there before the first keystroke, so nothing below it moves.
  test('keeps its row while the form is clean', () => {
    render(<FormDraftStatus dirty={false} storageError={false} />)
    expect(screen.getByTestId('form-draft-status')).toHaveClass('min-h-7')
    expect(screen.queryByTestId('unsaved-draft-badge')).not.toBeInTheDocument()
  })

  test('field errors win over the unsaved note', () => {
    render(<FormDraftStatus dirty storageError={false} errorCount={2} />)
    expect(screen.getAllByTestId('unsaved-draft-badge')).toHaveLength(1)
    expect(screen.getByTestId('unsaved-draft-badge')).toHaveTextContent('2 fields need attention')
  })
})
