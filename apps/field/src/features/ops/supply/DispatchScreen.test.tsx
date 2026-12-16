import { act, fireEvent, render, screen } from '@testing-library/react'
import { beforeEach, describe, expect, test, vi } from 'vitest'

const useSupplyTransfers = vi.fn()
const useDispatchOptions = vi.fn()
const useLotStock = vi.fn()
const warehouse = { mutate: vi.fn(), reset: vi.fn(), isPending: false, error: null }
const dispatch = { mutate: vi.fn(), isPending: false, error: null as unknown, isSuccess: false, reset: vi.fn() }

vi.mock('@/features/ops/supply/useSupply', () => ({
  useSupplyTransfers: () => useSupplyTransfers(),
  useDispatchOptions: () => useDispatchOptions(),
  useLotStock: (lotId: string) => useLotStock(lotId),
  useDispatch: () => dispatch,
  useSaveWarehouse: () => warehouse,
}))

// The buy card has its own tests.
vi.mock('@/features/ops/supply/BuyHarvestCard', () => ({ BuyHarvestCard: () => <div data-testid="buy-card" /> }))
vi.mock('@tanstack/react-router', () => ({
  Link: ({ children, to, ...rest }: { children: React.ReactNode; to: string }) => <a href={to} {...rest}>{children}</a>,
}))

const { DispatchScreen } = await import('@/features/ops/supply/DispatchScreen')

/** The screen on step 2, Send to shop. */
function renderSend() {
  render(<DispatchScreen />)
  fireEvent.click(screen.getByTestId('dispatch-tab-send'))
}

describe('two steps (QA #10)', () => {
  test('opens on step 1, Buy harvest; step 2 holds the send form and the sent transfers', () => {
    render(<DispatchScreen />)
    expect(screen.getByTestId('dispatch-tab-buy')).toHaveAttribute('aria-selected', 'true')
    expect(screen.getByTestId('buy-card')).toBeInTheDocument()
    expect(screen.queryByTestId('dispatch-form')).toBeNull()

    fireEvent.click(screen.getByTestId('dispatch-tab-send'))
    expect(screen.getByTestId('dispatch-tab-send')).toHaveAttribute('aria-selected', 'true')
    expect(screen.queryByTestId('buy-card')).toBeNull()
    expect(screen.getByRole('heading', { name: 'Send lot stock to a shop' })).toBeInTheDocument()
    expect(screen.getByTestId('supply-transfer-row')).toBeInTheDocument()
  })

  test('a disabled Send says what is missing', () => {
    renderSend()
    expect(screen.getByTestId('dispatch-send-reason')).toHaveTextContent('Choose a link, lot and warehouse, and enter a quantity.')
    fill()
    expect(screen.queryByTestId('dispatch-send-reason')).toBeNull()
  })

  test('with no accepted link, the link list says why and points to Supply links', () => {
    useDispatchOptions.mockReturnValue({ isLoading: false, error: null, data: { links: [], lots: [], warehouses: [], receiving_warehouses: [], can_create_warehouse: false } })
    renderSend()
    expect(screen.getByTestId('dispatch-no-link')).toHaveTextContent('No shop has accepted a supply link yet.')
    expect(screen.getByTestId('dispatch-open-links')).toHaveAttribute('href', '/ops/supply-links')
    expect(screen.getByTestId('dispatch-no-lots')).toHaveTextContent('Buy harvest in step 1 first.')
    expect(screen.getByTestId('dispatch-no-warehouses')).toHaveTextContent('No warehouse is set up.')
    expect(screen.queryByTestId('warehouse-create')).toBeNull()
  })

  test('only the permitted user can set up the first warehouse, once', () => {
    useDispatchOptions.mockReturnValue({ data: { links: [], lots: [], warehouses: [], receiving_warehouses: [], can_create_warehouse: true } })
    render(<DispatchScreen />)
    expect(screen.getByTestId('warehouse-create')).toBeDisabled()
    fireEvent.change(screen.getByLabelText('Warehouse name'), { target: { value: '  Iringa  ' } })
    fireEvent.click(screen.getByTestId('warehouse-create'))
    fireEvent.click(screen.getByTestId('warehouse-create'))
    expect(warehouse.mutate).toHaveBeenCalledTimes(1)
    expect(warehouse.mutate).toHaveBeenCalledWith({ action: 'create', name: 'Iringa' }, expect.anything())
  })

  test('a configured warehouse without free stock does not need another warehouse', () => {
    useDispatchOptions.mockReturnValue({ data: {
      links: [], lots: [], warehouses: [], receiving_warehouses: [{ id: 'wh1', name: 'Iringa' }], can_create_warehouse: true,
    } })
    renderSend()
    expect(screen.getByTestId('dispatch-no-free-stock')).toHaveTextContent('No stock is available to send.')
    expect(screen.queryByTestId('warehouse-create')).toBeNull()
    expect(screen.queryByTestId('dispatch-no-warehouses')).toBeNull()
  })
})

const link = (id: string, name: string) => ({ id, partner: { id: `w-${id}`, name: `slug-${id}`, display_name: name } })

beforeEach(() => {
  vi.clearAllMocks()
  dispatch.error = null
  // The API lists live links only.
  useDispatchOptions.mockReturnValue({
    isLoading: false,
    error: null,
    data: {
      links: [link('l1', 'AFM shop')],
      lots: [{ id: 'lot1', code: 'ILU-H-2026-01' }],
      warehouses: [{ id: 'wh1', name: 'Iringa store' }],
      receiving_warehouses: [{ id: 'wh1', name: 'Iringa store' }, { id: 'wh2', name: 'Mgama shed' }],
      default_warehouse_id: 'wh1',
      can_create_warehouse: false,
    },
  })
  useLotStock.mockImplementation((lotId: string) =>
    lotId
      ? { isLoading: false, error: null, data: [{ warehouse_id: 'wh1', level: '40.00', reserved: '5.00', available: '35.00' }] }
      : { isLoading: false, error: null, data: undefined },
  )
  useSupplyTransfers.mockReturnValue({
    isLoading: false,
    error: null,
    data: [
      {
        id: 't1',
        link_id: 'l1',
        direction: 'outgoing',
        partner: { id: 'w-l1', name: 'afm-shop', display_name: 'AFM shop' },
        from_lot: { code: 'ILU-H-2026-01', public_code: 'ABCDEFGH23' },
        quantity: '40.00',
        status: 'dispatched',
        dispatched_at: '2026-10-31T09:00:00Z',
        to_lot: null,
        received_quantity: null,
        received_at: null,
      },
    ],
  })
})

function fill() {
  fireEvent.change(screen.getByTestId('dispatch-link'), { target: { value: 'l1' } })
  fireEvent.change(screen.getByTestId('dispatch-lot'), { target: { value: 'lot1' } })
  fireEvent.change(screen.getByTestId('dispatch-warehouse'), { target: { value: 'wh1' } })
  fireEvent.change(screen.getByTestId('dispatch-quantity'), { target: { value: '12.50' } })
}

describe('the form', () => {
  test('offers only live links', () => {
    renderSend()
    const options = Array.from(screen.getByTestId('dispatch-link').querySelectorAll('option[value]:not([value=""])'))
    expect(options.map((o) => o.textContent)).toEqual(['AFM shop'])
  })

  test('send stays off until every field is filled', () => {
    renderSend()
    expect(screen.getByTestId('dispatch-send')).toBeDisabled()
    fill()
    expect(screen.getByTestId('dispatch-send')).toBeEnabled()
  })

  test('cancel in the dialog sends nothing', () => {
    renderSend()
    fill()
    fireEvent.click(screen.getByTestId('dispatch-send'))
    expect(screen.getByTestId('confirm-dialog')).toHaveTextContent('12.50')
    expect(screen.getByTestId('confirm-dialog')).toHaveTextContent('ILU-H-2026-01')
    expect(screen.getByTestId('confirm-dialog')).toHaveTextContent('AFM shop')
    fireEvent.click(screen.getByTestId('confirm-dialog-cancel'))
    expect(dispatch.mutate).not.toHaveBeenCalled()
    expect(screen.queryByTestId('confirm-dialog')).toBeNull()
  })

  test('confirm sends exactly one transfer, even on a double tap', () => {
    renderSend()
    fill()
    fireEvent.click(screen.getByTestId('dispatch-send'))
    fireEvent.click(screen.getByTestId('confirm-dialog-confirm'))
    fireEvent.click(screen.getByTestId('confirm-dialog-confirm'))
    expect(dispatch.mutate).toHaveBeenCalledTimes(1)
    expect(dispatch.mutate.mock.calls[0][0]).toEqual({
      linkId: 'l1',
      lotId: 'lot1',
      warehouseId: 'wh1',
      quantity: '12.50',
      idempotencyKey: expect.stringMatching(/^[0-9a-f-]{36}$/),
    })
  })

  // A resend of the same transfer after a lost reply replays the first answer (one transfer); a
  // changed form or a sent transfer starts a new attempt.
  test('the Idempotency-Key lasts until a transfer is sent, even across edits', () => {
    renderSend()
    fill()
    const send = () => {
      fireEvent.click(screen.getByTestId('dispatch-send'))
      fireEvent.click(screen.getByTestId('confirm-dialog-confirm'))
    }
    const settle = (call: number, ok = false) =>
      act(() => {
        if (ok) dispatch.mutate.mock.calls[call][1].onSuccess()
        dispatch.mutate.mock.calls[call][1].onSettled()
      })
    const key = (call: number) => dispatch.mutate.mock.calls[call][0].idempotencyKey

    send()
    settle(0)
    send()
    expect(key(1)).toBe(key(0))

    settle(1)
    fireEvent.change(screen.getByTestId('dispatch-quantity'), { target: { value: '10' } })
    send()
    // The first send may have landed with its reply lost: the same key makes the API refuse a changed body
    // instead of making a second transfer.
    expect(key(2)).toBe(key(1))

    settle(2, true)
    fireEvent.change(screen.getByTestId('dispatch-quantity'), { target: { value: '10' } })
    send()
    expect(key(3)).not.toBe(key(2))
  })

  test("shows the picked lot's stock per warehouse, for reading only", () => {
    renderSend()
    expect(screen.queryByTestId('dispatch-stock')).toBeNull()
    fireEvent.change(screen.getByTestId('dispatch-lot'), { target: { value: 'lot1' } })

    expect(useLotStock).toHaveBeenLastCalledWith('lot1')
    const row = screen.getByTestId('dispatch-stock-row')
    expect(row).toHaveTextContent('Iringa store')
    expect(row).toHaveTextContent('35 kg available')
    expect(row).toHaveTextContent('40 kg on hand, 5 kg held for orders')
  })

  test('fully reserved stock stays visible but cannot be sent', () => {
    useLotStock.mockReturnValue({ data: [{ warehouse_id: 'wh2', level: '10.00', reserved: '10.00', available: '0.00' }] })
    renderSend()
    fill()
    expect(screen.getByTestId('dispatch-stock-row')).toHaveTextContent('Mgama shed')
    expect(screen.getByTestId('dispatch-no-free-stock')).toHaveTextContent('Choose another lot.')
    expect(screen.getByTestId('dispatch-warehouse').querySelectorAll('option')).toHaveLength(1)
    expect(screen.getByTestId('dispatch-send')).toBeDisabled()
  })

  test('a lot with no stock says so', () => {
    useLotStock.mockReturnValue({ isLoading: false, error: null, data: [] })
    renderSend()
    fireEvent.change(screen.getByTestId('dispatch-lot'), { target: { value: 'lot1' } })
    expect(screen.getByTestId('dispatch-stock')).toHaveTextContent('This lot holds no stock.')
  })

  test("the API's refusal is shown as written", () => {
    dispatch.error = { response: { status: 403, data: { message: 'The supply link is not live.' } } }
    renderSend()
    expect(screen.getByTestId('dispatch-error')).toHaveTextContent('The supply link is not live.')
  })
})

describe('sent transfers', () => {
  test('lists each with its lot, partner, quantity and state', () => {
    renderSend()
    const row = screen.getByTestId('supply-transfer-row')
    expect(row).toHaveTextContent('ILU-H-2026-01')
    expect(row).toHaveTextContent('AFM shop')
    expect(row).toHaveTextContent('40 kg · Dispatched')
  })
})

describe('warehouse management', () => {
  const manage = (permissions: Record<string, boolean>) => {
    useDispatchOptions.mockReturnValue({ data: {
      links: [], lots: [], warehouses: [], receiving_warehouses: [{ id: 'wh1', name: 'Iringa' }, { id: 'wh2', name: 'Hill' }],
      default_warehouse_id: 'wh1', ...permissions,
    } })
    render(<DispatchScreen />)
    fireEvent.click(screen.getByRole('button', { name: 'Manage warehouses' }))
  }

  test('a second warehouse can be added independently of rename and default permissions', () => {
    manage({ can_create_warehouse: true })
    expect(screen.queryByRole('button', { name: /Rename/ })).toBeNull()
    expect(screen.queryByRole('button', { name: /Set as default/ })).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Add warehouse' }))
    fireEvent.change(screen.getByTestId('warehouse-name'), { target: { value: 'River' } })
    fireEvent.click(screen.getByTestId('warehouse-create'))
    expect(warehouse.mutate).toHaveBeenCalledWith({ action: 'create', name: 'River' }, expect.anything())
  })

  test('rename uses the selected warehouse and never changes the default', () => {
    manage({ can_update_warehouse: true })
    expect(screen.queryByRole('button', { name: 'Add warehouse' })).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Rename Hill' }))
    expect(screen.getByTestId('warehouse-name')).toHaveValue('Hill')
    fireEvent.change(screen.getByTestId('warehouse-name'), { target: { value: 'Hill store' } })
    fireEvent.click(screen.getByTestId('warehouse-rename'))
    expect(warehouse.mutate).toHaveBeenCalledWith({ action: 'rename', id: 'wh2', name: 'Hill store' }, expect.anything())
  })

  test('only the other warehouse can become the default, after confirmation', () => {
    manage({ can_set_default_warehouse: true })
    expect(screen.queryByRole('button', { name: 'Set as default Iringa' })).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Set as default Hill' }))
    expect(warehouse.mutate).not.toHaveBeenCalled()
    fireEvent.click(screen.getByTestId('confirm-dialog-confirm'))
    expect(warehouse.mutate).toHaveBeenCalledWith({ action: 'default', id: 'wh2' }, expect.anything())
  })
})
