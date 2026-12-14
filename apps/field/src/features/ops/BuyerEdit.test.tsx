import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, test, vi } from 'vitest'

const update = { mutate: vi.fn(), isPending: false, isSuccess: false, error: null as unknown, reset: vi.fn() }
vi.mock('@/features/ops/useOpsReference', () => ({
  useUpdateBuyer: () => update,
  BUYER_CHANNELS: ['direct', 'afm', 'other'],
}))

const { BuyerActions, BuyerEditPanel } = await import('@/features/ops/BuyerEdit')
await import('@/i18n')

const buyer = (over: Record<string, unknown> = {}) => ({
  id: 'b1',
  name: 'Iringa Grain',
  channel: 'direct' as const,
  contact_note: null,
  is_active: true,
  ...over,
})

beforeEach(() => {
  vi.clearAllMocks()
  update.isPending = false
  update.isSuccess = false
  update.error = null
})

describe('row actions', () => {
  test('an active buyer can be edited or deactivated', async () => {
    const onEdit = vi.fn()
    render(<BuyerActions buyer={buyer()} onEdit={onEdit} />)

    await userEvent.click(screen.getByTestId('buyer-edit'))
    expect(onEdit).toHaveBeenCalledWith(buyer())

    await userEvent.click(screen.getByTestId('buyer-toggle-active'))
    expect(update.mutate).toHaveBeenCalledWith({ id: 'b1', is_active: false })
    expect(screen.getByTestId('buyer-toggle-active')).toHaveTextContent('Deactivate')
  })

  test('a retired buyer can be brought back', async () => {
    render(<BuyerActions buyer={buyer({ is_active: false })} onEdit={vi.fn()} />)

    expect(screen.getByTestId('buyer-toggle-active')).toHaveTextContent('Reactivate')
    await userEvent.click(screen.getByTestId('buyer-toggle-active'))
    expect(update.mutate).toHaveBeenCalledWith({ id: 'b1', is_active: true })
  })

  test("a refused change shows the API's words at the row", () => {
    update.error = { response: { status: 403, data: { message: 'Only ops or admin may do this.' } } }
    render(<BuyerActions buyer={buyer()} onEdit={vi.fn()} />)

    expect(screen.getByTestId('buyer-toggle-error')).toHaveTextContent('Only ops or admin may do this.')
  })
})

describe('edit panel', () => {
  test('starts from the buyer and sends the new name and channel', async () => {
    render(<BuyerEditPanel buyer={buyer()} onClose={vi.fn()} />)

    const name = screen.getByTestId('buyer-edit-name')
    expect(name).toHaveValue('Iringa Grain')
    await userEvent.clear(name)
    await userEvent.type(name, '  Iringa Millers ')
    await userEvent.click(screen.getByTestId('buyer-edit-channel'))
    await userEvent.click(await screen.findByRole('option', { name: 'AFM (African Farmers Market)' }))
    await userEvent.click(screen.getByTestId('buyer-edit-save'))

    expect(update.mutate).toHaveBeenCalledTimes(1)
    expect(update.mutate.mock.calls[0][0]).toEqual({ id: 'b1', name: 'Iringa Millers', channel: 'afm' })
  })

  test.each([['  Call Juma  ', 'Call Juma'], ['   ', null]])('edits and clears the contact note with "%s"', async (input, expected) => {
    render(<BuyerEditPanel buyer={buyer({ contact_note: 'Collect at noon' })} onClose={vi.fn()} />)
    const contact = screen.getByTestId('buyer-edit-contact-note')
    expect(contact).toHaveValue('Collect at noon')
    await userEvent.clear(contact)
    await userEvent.type(contact, input!)
    await userEvent.click(screen.getByTestId('buyer-edit-save'))
    expect(update.mutate.mock.calls[0][0]).toMatchObject({ contact_note: expected })
  })

  test('closes once saved', async () => {
    const onClose = vi.fn()
    render(<BuyerEditPanel buyer={buyer()} onClose={onClose} />)
    await userEvent.click(screen.getByTestId('buyer-edit-save'))
    update.mutate.mock.calls[0][1].onSuccess()

    expect(onClose).toHaveBeenCalled()
  })

  test("the API's refusal of the name sits under the name", () => {
    update.error = { isAxiosError: true, response: { status: 422, data: { message: 'invalid', errors: { name: ['The name has already been taken.'] } } } }
    render(<BuyerEditPanel buyer={buyer()} onClose={vi.fn()} />)

    expect(screen.getByTestId('buyer-edit-name-error')).toHaveTextContent('The name has already been taken.')
    expect(screen.queryByTestId('buyer-edit-error')).not.toBeInTheDocument()
  })

  test('cancel sends nothing', async () => {
    const onClose = vi.fn()
    render(<BuyerEditPanel buyer={buyer()} onClose={onClose} />)
    await userEvent.click(screen.getByTestId('buyer-edit-cancel'))

    expect(onClose).toHaveBeenCalled()
    expect(update.mutate).not.toHaveBeenCalled()
  })
})
