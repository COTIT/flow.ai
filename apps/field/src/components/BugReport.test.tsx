import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'

const captureScreen = vi.fn()
const submitBugReport = vi.fn()
vi.mock('@/lib/bugReports', () => ({ captureScreen: () => captureScreen(), submitBugReport: (i: unknown) => submitBugReport(i) }))

const { BugReportProvider } = await import('@/components/BugReport')
const { useReportBug } = await import('@/components/bugReportContext')
const { clearTrail, recordTrail } = await import('@/lib/bugTrail')
await import('@/i18n')

/** Any control elsewhere in the shell (a menu item, an error's link) that opens the same sheet. */
function ElsewhereLink() {
  const report = useReportBug()
  return report ? (
    <button type="button" data-testid="elsewhere" onClick={report}>
      Report
    </button>
  ) : null
}

function renderButton(enabled = true) {
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { mutations: { retry: false } } })}>
      <BugReportProvider enabled={enabled}>
        <ElsewhereLink />
      </BugReportProvider>
    </QueryClientProvider>,
  )
}

// Brenda #16: the round button was a mystery on phones and unlabelled on a laptop.
test('the floating button is gone on phones and carries a visible label on a laptop', () => {
  renderButton()
  const fab = screen.getByTestId('bug-fab')
  expect(fab.className).toMatch(/(^|\s)hidden(\s|$)/)
  expect(fab.className).toMatch(/\bsm:flex\b/)
  expect(screen.getByTestId('bug-fab-tooltip')).toHaveTextContent('Report a problem')
})

test('any other control in the shell opens the same sheet', async () => {
  renderButton()
  await userEvent.click(screen.getByTestId('elsewhere'))
  expect(await screen.findByTestId('bug-sheet')).toBeInTheDocument()
})

test('signed out there is no button and no other control is offered', () => {
  renderButton(false)
  expect(screen.queryByTestId('bug-fab')).not.toBeInTheDocument()
  expect(screen.queryByTestId('elsewhere')).not.toBeInTheDocument()
})

beforeEach(() => {
  clearTrail()
  captureScreen.mockReset().mockResolvedValue(new Blob(['png'], { type: 'image/png' }))
  submitBugReport.mockReset().mockResolvedValue(undefined)
  URL.createObjectURL = vi.fn(() => 'blob:preview')
  URL.revokeObjectURL = vi.fn()
})

test('the button opens a sheet holding the screenshot and the steps taken before the tap', async () => {
  recordTrail('nav', '(start) → /farm')
  recordTrail('click', 'link "Surveys" [nav-surveys]')
  renderButton()
  await userEvent.click(screen.getByTestId('bug-fab'))

  expect(await screen.findByTestId('bug-sheet')).toBeInTheDocument()
  expect(screen.getByTestId('bug-screenshot')).toHaveAttribute('src', 'blob:preview')
  expect(screen.getByTestId('bug-actions')).toHaveTextContent('Recent steps attached: 2')
  expect(screen.getByTestId('bug-actions')).toHaveTextContent('link "Surveys" [nav-surveys]')
})

test('a description is required', async () => {
  renderButton()
  await userEvent.click(screen.getByTestId('bug-fab'))
  await userEvent.click(await screen.findByTestId('bug-submit'))

  expect(screen.getByTestId('bug-description-error')).toHaveTextContent('Describe what went wrong.')
  expect(submitBugReport).not.toHaveBeenCalled()
})

test('without a screenshot a photo is required, and with one the report goes', async () => {
  captureScreen.mockResolvedValue(null)
  renderButton()
  await userEvent.click(screen.getByTestId('bug-fab'))
  expect(await screen.findByTestId('bug-screenshot-failed')).toBeInTheDocument()

  await userEvent.type(screen.getByTestId('bug-description'), 'Survey list stays empty')
  await userEvent.click(screen.getByTestId('bug-submit'))
  expect(screen.getByTestId('bug-image-error')).toBeInTheDocument()
  expect(submitBugReport).not.toHaveBeenCalled()

  const photo = new File(['jpg'], 'screen.jpg', { type: 'image/jpeg' })
  await userEvent.upload(screen.getByTestId('bug-photo'), photo)
  expect(screen.getByTestId('bug-photo-preview')).toBeInTheDocument()
  await userEvent.click(screen.getByTestId('bug-submit'))

  await waitFor(() =>
    expect(submitBugReport).toHaveBeenCalledWith(
      expect.objectContaining({ id: expect.stringMatching(/^[0-9a-f-]{36}$/), description: 'Survey list stays empty', screenshot: null, photo }),
    ),
  )
  expect(await screen.findByTestId('bug-sent')).toHaveTextContent('Thank you. Your report was sent.')
  await waitFor(() => expect(screen.queryByTestId('bug-sheet')).not.toBeInTheDocument())
})

// A native file input draws "Choose file / No file chosen" in the browser's
// language, which a Swahili officer on an English phone cannot read. The
// sheet draws its own button and says what is chosen.
test('the photo picker speaks the language on screen and names the chosen file', async () => {
  const i18n = (await import('@/i18n')).default
  await i18n.changeLanguage('sw')
  try {
    renderButton()
    await userEvent.click(screen.getByTestId('bug-fab'))
    await screen.findByTestId('bug-sheet')

    expect(screen.getByTestId('bug-photo-pick')).toHaveTextContent('Chagua picha')
    expect(screen.getByTestId('bug-photo-name')).toHaveTextContent('Hakuna picha iliyochaguliwa')

    await userEvent.upload(screen.getByTestId('bug-photo'), new File(['jpg'], 'skrini.jpg', { type: 'image/jpeg' }))
    expect(screen.getByTestId('bug-photo-name')).toHaveTextContent('skrini.jpg')
  } finally {
    await i18n.changeLanguage('en')
  }
})

test('a refused report keeps the sheet open with the API message, and a retry sends the same id', async () => {
  submitBugReport.mockRejectedValueOnce({
    isAxiosError: true,
    response: { status: 422, data: { message: 'invalid', errors: { photo: ['The photo must be at most 5 MB.'] } } },
  })
  renderButton()
  await userEvent.click(screen.getByTestId('bug-fab'))
  await userEvent.type(await screen.findByTestId('bug-description'), 'x')
  await userEvent.click(screen.getByTestId('bug-submit'))

  expect(await screen.findByTestId('bug-send-error')).toHaveTextContent('The photo must be at most 5 MB.')
  expect(screen.getByTestId('bug-sheet')).toBeInTheDocument()

  await userEvent.click(screen.getByTestId('bug-submit'))
  await waitFor(() => expect(submitBugReport).toHaveBeenCalledTimes(2))
  expect(submitBugReport.mock.calls[1][0].id).toBe(submitBugReport.mock.calls[0][0].id)
})

test('a report sent with no answer reads as no network, never axios wording', async () => {
  submitBugReport.mockRejectedValueOnce(Object.assign(new Error('Network Error'), { isAxiosError: true, code: 'ERR_NETWORK' }))
  renderButton()
  await userEvent.click(screen.getByTestId('bug-fab'))
  await userEvent.type(await screen.findByTestId('bug-description'), 'x')
  await userEvent.click(screen.getByTestId('bug-submit'))

  const banner = await screen.findByTestId('bug-send-error')
  expect(banner).toHaveTextContent('No network. Check your connection and try again.')
  expect(banner).not.toHaveTextContent('Network Error')
})
