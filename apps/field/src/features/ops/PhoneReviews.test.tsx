import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, test, vi } from 'vitest'

const list = vi.fn()
const decide = vi.fn()
vi.mock('@/app/workspace', () => ({ workspaceId: () => 'w1' }))
vi.mock('@sayla/api-client/endpoints/farm-records', () => ({
  farmRecordsPhoneReviews: (...args: unknown[]) => list(...args),
  farmRecordsPhoneDecide: (...args: unknown[]) => decide(...args),
}))

const { PhoneReviews } = await import('./PhoneReviews')
await import('@/i18n')

test('only independent reviewers can act, with a reason, and historical records stay read-only', async () => {
  const item = { village: 'Ilundo', created_at: '2026-04-01T10:00:00Z', phone_suffix: '5678', status: 'pending' }
  list.mockResolvedValue({ data: [
    { ...item, id: 'one', household: 'Kimaro', can_review: true },
    { ...item, id: 'two', household: 'Mlowe', can_review: false },
    { ...item, id: null, household: 'Sanga', household_id: 'h3', status: 'historical', can_review: false },
  ], meta: { last_page: 1 } })
  decide.mockResolvedValue({ message: 'ok' })
  const client = new QueryClient()
  render(<QueryClientProvider client={client}><PhoneReviews /></QueryClientProvider>)
  expect(list).not.toHaveBeenCalled()
  await userEvent.click(screen.getByText('Shared phone reviews'))
  const section = await screen.findByRole('region', { name: /Kimaro/ })
  expect(screen.getAllByRole('textbox')).toHaveLength(1)
  expect(within(screen.getByRole('region', { name: /Sanga/ })).getByText(/Historical record/)).toBeInTheDocument()
  expect(screen.getByText(/Another manager/)).toBeInTheDocument()
  expect(within(section).getByRole('button', { name: 'Approve' })).toBeDisabled()
  await userEvent.type(within(section).getByRole('textbox'), 'Same household')
  await userEvent.click(within(section).getByRole('button', { name: 'Reject' }))
  await screen.findByRole('status')
  expect(decide).toHaveBeenCalledExactlyOnceWith('w1', 'one', { approve: false, reason: 'Same household' })
})
