import { act, fireEvent, render, screen, within } from '@testing-library/react'
import { beforeEach, describe, expect, test, vi } from 'vitest'

const useSupplyLinks = vi.fn()
const grant = { mutate: vi.fn(), isPending: false, error: null as unknown, isSuccess: false }
const revoke = { mutate: vi.fn(), isPending: false, error: null as unknown }

/** The API names `w-shop`; any other id is refused as the grant would refuse it. */
const lookups: string[] = []
const refusedId = { response: { status: 422, data: { message: 'invalid', errors: { to_workspace_id: ['The to workspace id must be a valid UUID.'] } } } }
const useLinkPartner = (id: string) => {
  if (id) lookups.push(id)
  if (id === 'w-shop') return { data: { id, name: 'afm-shop', display_name: 'AFM shop' }, error: null, isFetching: false }
  return { data: undefined, error: id ? refusedId : null, isFetching: false }
}

vi.mock('@/features/ops/supply/useSupply', () => ({
  useSupplyLinks: () => useSupplyLinks(),
  useGrantLink: () => grant,
  useRevokeLink: () => revoke,
  useLinkPartner: (id: string) => useLinkPartner(id),
}))

/** Types the shop id and waits out the lookup's pause. */
function typeShop(value: string) {
  fireEvent.change(screen.getByTestId('supply-grant-to'), { target: { value } })
  act(() => vi.advanceTimersByTime(500))
}

const { SupplyLinksScreen } = await import('@/features/ops/supply/SupplyLinksScreen')

const link = (id: string, status: string, fields: string[] = ['village']) => ({
  id,
  direction: 'outgoing',
  partner: { id: 'w-shop', name: 'afm-shop', display_name: 'AFM shop' },
  fields,
  status,
  granted_at: '2026-10-30T08:00:00Z',
  accepted_at: null,
  revoked_at: null,
})

beforeEach(() => {
  vi.clearAllMocks()
  vi.useFakeTimers()
  lookups.length = 0
  grant.error = null
  revoke.error = null
  useSupplyLinks.mockReturnValue({ isLoading: false, error: null, data: [link('l1', 'live'), link('l2', 'revoked', [])] })
  return () => vi.useRealTimers()
})

describe('the list', () => {
  test('shows each outgoing link with its partner, state and allow-list', () => {
    render(<SupplyLinksScreen />)
    const rows = screen.getAllByTestId('supply-link-row')
    expect(rows).toHaveLength(2)
    expect(rows[0]).toHaveTextContent('AFM shop')
    expect(rows[0]).toHaveTextContent('Live')
    expect(rows[0]).toHaveTextContent('Village')
    expect(rows[1]).toHaveTextContent('Revoked')
  })

  // A field the bundle does not know yet reads as a word, never as its code.
  test('an unknown shared field is not shown as its code', () => {
    useSupplyLinks.mockReturnValue({ isLoading: false, error: null, data: [link('l1', 'live', ['farm_gps'])] })
    render(<SupplyLinksScreen />)
    const row = screen.getByTestId('supply-link-row')
    expect(row).not.toHaveTextContent('farm_gps')
    expect(row).toHaveTextContent('Other')
  })

  test('a revoked link offers no revoke', () => {
    render(<SupplyLinksScreen />)
    const rows = screen.getAllByTestId('supply-link-row')
    expect(within(rows[0]).getByTestId('supply-link-revoke')).toBeInTheDocument()
    expect(within(rows[1]).queryByTestId('supply-link-revoke')).toBeNull()
  })

  test('a failed read shows the API message', () => {
    useSupplyLinks.mockReturnValue({
      isLoading: false,
      error: { response: { status: 403, data: { message: 'Only workspace admins may do this.' } } },
      data: undefined,
      refetch: vi.fn(),
    })
    render(<SupplyLinksScreen />)
    expect(screen.getByTestId('error-state')).toHaveTextContent('Only workspace admins may do this.')
  })
})

describe('naming the shop before granting (QA #11)', () => {
  test('nothing is granted until the id names a shop; the button then names it', () => {
    render(<SupplyLinksScreen />)
    expect(screen.getByTestId('supply-grant-submit')).toBeDisabled()
    expect(screen.getByTestId('supply-grant-reason')).toHaveTextContent("Enter the shop's workspace id")

    typeShop('w-shop')
    expect(screen.getByTestId('supply-grant-submit')).toBeEnabled()
    expect(screen.getByTestId('supply-grant-submit')).toHaveTextContent('Grant link to AFM shop')
    expect(screen.queryByTestId('supply-grant-reason')).toBeNull()
  })

  test("a malformed id gets a localized correction at the field and cannot grant", () => {
    render(<SupplyLinksScreen />)
    typeShop('w-shp')
    expect(screen.getByTestId('supply-grant-to-error')).toHaveTextContent('Check the workspace ID with the shop')
    expect(screen.getByTestId('supply-grant-to')).toHaveAccessibleDescription(/Check the workspace ID with the shop/)
    expect(screen.getByTestId('supply-grant-submit')).toBeDisabled()
    expect(screen.getByTestId('supply-grant-reason')).toHaveTextContent('Check the workspace id above.')
  })

  test('waits for a pause in typing before asking, and a changed id is asked again', () => {
    render(<SupplyLinksScreen />)
    fireEvent.change(screen.getByTestId('supply-grant-to'), { target: { value: 'w-s' } })
    fireEvent.change(screen.getByTestId('supply-grant-to'), { target: { value: 'w-shop' } })
    expect(lookups).toEqual([])
    expect(screen.getByTestId('supply-grant-reason')).toHaveTextContent('Looking up the shop')
    act(() => vi.advanceTimersByTime(500))
    expect(new Set(lookups)).toEqual(new Set(['w-shop']))

    fireEvent.change(screen.getByTestId('supply-grant-to'), { target: { value: 'w-shop2' } })
    expect(screen.getByTestId('supply-grant-submit')).toBeDisabled()
  })
})

describe('granting', () => {
  test('sends the target workspace and the ticked fields', () => {
    render(<SupplyLinksScreen />)
    typeShop(' w-shop ')
    fireEvent.click(screen.getByTestId('supply-grant-field-village'))
    fireEvent.click(screen.getByTestId('supply-grant-field-harvest_window'))
    fireEvent.click(screen.getByTestId('supply-grant-submit'))

    expect(grant.mutate).toHaveBeenCalledTimes(1)
    expect(grant.mutate.mock.calls[0][0]).toEqual({
      toWorkspaceId: 'w-shop',
      fields: ['village', 'harvest_window'],
      idempotencyKey: expect.stringMatching(/^[0-9a-f-]{36}$/),
    })
  })

  // A retry of the same grant after a lost reply replays the first answer; a changed form or a
  // granted link starts a new attempt (the API refuses one key over two different bodies).
  test('the Idempotency-Key lasts until a link is granted, even across edits', () => {
    render(<SupplyLinksScreen />)
    typeShop('w-shop')
    fireEvent.click(screen.getByTestId('supply-grant-submit'))
    grant.mutate.mock.calls[0][1].onSettled()
    fireEvent.click(screen.getByTestId('supply-grant-submit'))
    const key = (call: number) => grant.mutate.mock.calls[call][0].idempotencyKey
    expect(key(1)).toBe(key(0))

    grant.mutate.mock.calls[1][1].onSettled()
    fireEvent.click(screen.getByTestId('supply-grant-field-village'))
    fireEvent.click(screen.getByTestId('supply-grant-submit'))
    // A lost reply may hide a granted link: keeping the key makes the API refuse the changed body, not grant twice.
    expect(key(2)).toBe(key(1))

    act(() => {
      grant.mutate.mock.calls[2][1].onSuccess()
      grant.mutate.mock.calls[2][1].onSettled()
    })
    typeShop('w-shop')
    fireEvent.click(screen.getByTestId('supply-grant-submit'))
    expect(key(3)).not.toBe(key(2))
  })

  test('a second tap while the first is in flight sends nothing more', () => {
    render(<SupplyLinksScreen />)
    typeShop('w-shop')
    fireEvent.click(screen.getByTestId('supply-grant-submit'))
    fireEvent.click(screen.getByTestId('supply-grant-submit'))
    expect(grant.mutate).toHaveBeenCalledTimes(1)
  })

  test("the API's refusal is shown as written", () => {
    grant.error = { response: { status: 409, data: { message: 'A pending or live link already exists.' } } }
    render(<SupplyLinksScreen />)
    expect(screen.getByTestId('supply-grant-error')).toHaveTextContent('A pending or live link already exists.')
  })
})

describe('revoking', () => {
  test('cancel sends nothing, confirm revokes that link', () => {
    render(<SupplyLinksScreen />)
    fireEvent.click(screen.getByTestId('supply-link-revoke'))
    fireEvent.click(screen.getByTestId('confirm-dialog-cancel'))
    expect(revoke.mutate).not.toHaveBeenCalled()

    fireEvent.click(screen.getByTestId('supply-link-revoke'))
    fireEvent.click(screen.getByTestId('confirm-dialog-confirm'))
    fireEvent.click(screen.getByTestId('confirm-dialog-confirm'))
    expect(revoke.mutate).toHaveBeenCalledTimes(1)
    expect(revoke.mutate.mock.calls[0][0]).toBe('l1')
  })
})
