import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, test, vi } from 'vitest'

import { BugReportContext } from '@/components/bugReportContext'
import { EmptyState } from '@/components/EmptyState'
import { ErrorState } from '@/components/ErrorState'
import { FormDraftStatus } from '@/components/FormDraftStatus'
import '@/i18n'

describe('EmptyState', () => {
  // "Zero rows is a legitimate answer. RLS returning nothing means you may not
  // see this. Render an empty state, never an error, and never retry."
  test('states what is absent and offers no retry', () => {
    render(<EmptyState title="No requests yet" detail="Requests appear here once submitted." />)

    expect(screen.getByTestId('empty-state')).toBeInTheDocument()
    expect(screen.getByText('No requests yet')).toBeInTheDocument()
    expect(screen.getByText('Requests appear here once submitted.')).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: /retry|try again/i })).not.toBeInTheDocument()
  })

  test('is not announced as an error', () => {
    render(<EmptyState title="Nothing here" />)
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })
})

describe('ErrorState', () => {
  // Error contract §9: Postgres messages in this schema are written to be read
  // by humans. Surface them verbatim — never replace one with a generic toast.
  test('surfaces the database message verbatim', () => {
    const message = 'over-commitment: 4100.00 kg available, 4100.00 kg already committed, 100.00 kg requested'
    render(<ErrorState error={new Error(message)} />)

    expect(screen.getByTestId('error-state')).toBeInTheDocument()
    expect(screen.getByText(message)).toBeInTheDocument()
  })

  test('is announced as an alert, unlike an empty state', () => {
    render(<ErrorState error={new Error('boom')} />)
    expect(screen.getByRole('alert')).toBeInTheDocument()
  })

  // A 4xx is the API answering no, with its reason: a refusal to read and act on, not a failure.
  test('a refusal is a warning titled as one, with the reason as sent', () => {
    const refused = Object.assign(new Error('Request failed with status code 403'), {
      isAxiosError: true,
      response: { status: 403, data: { message: 'this payout is above the officer limit: ops or admin must pay it' } },
    })
    render(<ErrorState error={refused} />)

    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('Not accepted')
    expect(screen.getByTestId('error-state')).not.toHaveTextContent('Something went wrong')
  })

  test('a server failure is still an error', () => {
    const failed = Object.assign(new Error('Request failed with status code 503'), {
      isAxiosError: true,
      response: { status: 503, data: { message: 'service unavailable' } },
    })
    render(<ErrorState error={failed} />)
    expect(screen.getByRole('alert')).toHaveTextContent('Something went wrong')
  })

  test('offers retry only when a handler is given', () => {
    const { unmount } = render(<ErrorState error={new Error('boom')} />)
    expect(screen.queryByTestId('error-retry')).not.toBeInTheDocument()
    unmount()

    render(<ErrorState error={new Error('boom')} onRetry={() => {}} />)
    expect(screen.getByTestId('error-retry')).toBeInTheDocument()
  })


  /**
   * QA #4, #20, #25. "Surface them verbatim" is right about the messages the
   * SCHEMA writes, and was being applied to machine noise as well —
   * `pue_request_hours_per_day_check` and `TypeError: Failed to fetch` both
   * reached users as copy.
   */
  test('a check-constraint identifier is replaced by a sentence', () => {
    render(
      <ErrorState
        error={
          new Error(
            'new row for relation "pue_request" violates check constraint "pue_request_hours_per_day_check"',
          )
        }
      />,
    )

    expect(screen.getByTestId('error-state')).toHaveTextContent(/between 0 and 24/i)
    expect(screen.getByTestId('error-state')).not.toHaveTextContent('pue_request')
  })

  test('a request with no answer says No network, not the HTTP library wording', () => {
    render(<ErrorState error={Object.assign(new Error('Network Error'), { isAxiosError: true, code: 'ERR_NETWORK' })} />)

    expect(screen.getByTestId('error-state')).toHaveTextContent(/no network\. check your connection/i)
    expect(screen.getByTestId('error-state')).not.toHaveTextContent('Network Error')
  })

  // Brenda #31 (partial): offline is the commonest failure in the field; say so instead of
  // "Something went wrong".
  test('a load with no answer is titled as offline, not as something gone wrong', () => {
    render(<ErrorState error={Object.assign(new Error('Network Error'), { isAxiosError: true, code: 'ERR_NETWORK' })} />)

    expect(screen.getByRole('alert')).toHaveTextContent("You're offline. Check your signal and try again.")
    expect(screen.getByTestId('error-state')).not.toHaveTextContent('Something went wrong')
  })

  test('a failure while the browser reports itself offline is titled as offline too', () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(false)
    render(<ErrorState error={new Error('Failed to fetch dynamically imported module')} />)
    expect(screen.getByRole('alert')).toHaveTextContent("You're offline.")
    online.mockRestore()
  })

  // Brenda #16: an error is where a tester most wants to report from.
  test('offers Report this problem when the shell can take a report', async () => {
    const report = vi.fn()
    render(
      <BugReportContext value={report}>
        <ErrorState error={new Error('boom')} />
      </BugReportContext>,
    )
    const link = screen.getByTestId('error-report')
    expect(link).toHaveTextContent('Report this problem')
    expect(link).toHaveAttribute('data-bug-report')
    await userEvent.click(link)
    expect(report).toHaveBeenCalledOnce()
  })

  test('offers no report link signed out, or while offline (it could not be sent)', () => {
    const { unmount } = render(<ErrorState error={new Error('boom')} />)
    expect(screen.queryByTestId('error-report')).not.toBeInTheDocument()
    unmount()

    render(
      <BugReportContext value={() => {}}>
        <ErrorState error={Object.assign(new Error('Network Error'), { isAxiosError: true, code: 'ERR_NETWORK' })} />
      </BugReportContext>,
    )
    expect(screen.queryByTestId('error-report')).not.toBeInTheDocument()
  })

  test('a JS exception becomes something a field officer can act on', () => {
    render(<ErrorState error={new TypeError('x.map is not a function')} />)

    expect(screen.getByTestId('error-state')).not.toHaveTextContent('TypeError')
  })

  test('a malformed id does not show the parse failure', () => {
    render(<ErrorState error={new Error('invalid input syntax for type uuid: "nope"')} />)

    expect(screen.getByTestId('error-state')).not.toHaveTextContent('uuid')
  })

  // The regression that matters most: the mapping must not eat the messages
  // §9 exists to protect.
  test('and the schema own messages are still untouched', () => {
    const message =
      'over-commitment: 4100.00 kg available, 4100.00 kg already committed, 100.00 kg requested'
    render(<ErrorState error={new Error(message)} />)
    expect(screen.getByText(message)).toBeInTheDocument()
  })

  // The exception, for a user who does not read English: a message the app
  // names exactly is read from the bundle, carrying its values.
  test('a message the app names exactly is shown from the bundle, values intact', () => {
    render(<ErrorState error={new Error('question 4 is required')} />)
    expect(screen.getByText('Question 4 is required.')).toBeInTheDocument()
  })

  test('handles a non-Error thrown value without crashing', () => {
    render(<ErrorState error={'just a string'} />)
    expect(screen.getByText('just a string')).toBeInTheDocument()
  })
})

/**
 * Empty is an answer. Error is a failure. They must not rhyme — that is a
 * specification rule, not a preference, because "you may not see this" and
 * "something broke" ask the user for completely different next moves.
 */
describe('empty and error are not interchangeable', () => {
  test('empty is the shared EmptyState: no live region, no tone, nothing red', () => {
    render(<EmptyState title="No matching supply" detail="That is an honest zero." />)
    const empty = screen.getByTestId('empty-state')

    expect(empty.querySelector('[role]')).toBeNull()
    expect(empty.querySelector('[data-variant]')).toBeNull()
    expect(empty.innerHTML).not.toMatch(/flag|destructive|red/i)
  })

  test('error is the shared error Notice, announced at once, with its retry inside', () => {
    render(<ErrorState error={new Error('boom')} onRetry={() => {}} />)
    const notice = screen.getByTestId('error-state').querySelector('[data-variant="error"]')

    expect(notice).not.toBeNull()
    expect(notice).toHaveAttribute('role', 'alert')
    expect(notice).toHaveTextContent('Something went wrong')
    expect(notice).toContainElement(screen.getByTestId('error-retry'))
  })
})

describe('an unsent draft that could not be kept on the phone', () => {
  test('is a warning Notice, not a bare line of text', () => {
    render(<FormDraftStatus dirty storageError />)
    const notice = screen.getByTestId('draft-storage-error')

    expect(notice.querySelector('[data-variant="warning"][role="status"]')).not.toBeNull()
    expect(notice).toHaveTextContent('Could not save this draft on this device.')
    expect(screen.getByTestId('unsaved-draft-badge')).toBeInTheDocument()
  })
})

describe('the database sentence is never truncated', () => {
  // The message this has to hold, in full, on a phone. Two lines, and every
  // figure in it is one the user needs.
  const OVER_COMMITMENT =
    'over-commitment: 4100.00 kg available, 4100.00 kg already committed, 100.00 kg requested'

  test('it wraps rather than clipping', () => {
    render(<ErrorState error={new Error(OVER_COMMITMENT)} />)
    const message = screen.getByText(OVER_COMMITMENT)
    const style = message.getAttribute('style') ?? ''

    expect(message.className).not.toMatch(/truncate|line-clamp|whitespace-nowrap/)
    expect(style).not.toMatch(/text-overflow|white-space:\s*nowrap/)
    expect(style, 'figures in the sentence stack against the ones above').toMatch(/tabular-nums/)
  })

  test('the retry control stays optional and is a real button', () => {
    render(<ErrorState error={new Error(OVER_COMMITMENT)} onRetry={() => {}} />)
    expect(screen.getByTestId('error-retry').tagName).toBe('BUTTON')
  })
})
