import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, test, vi } from 'vitest'

const useVillageCapacity = vi.fn()
const mutateAsync = vi.fn()
const setCapacity = vi.fn()
const createState = { isPending: false, isError: false, error: null as Error | null, variables: undefined as unknown }
vi.mock('@/features/ops/useOpsReference', () => ({
  useCapacityHistory: () => ({ data: [{ id: 'future', effective_from: '2099-01-01', capacity_kw: '700', basis: 'planned', simultaneity_factor: '0.600' }] }),
  useVillageCapacity: () => useVillageCapacity(),
  useCreateVillage: () => ({ mutateAsync, reset: vi.fn(), ...createState }),
  useSetVillageCapacity: () => ({ mutateAsync: setCapacity, reset: vi.fn(), isPending: false, isError: false, error: null }),
}))
// The officer list (#3) has its own e2e spec; here it stays out of the way.
vi.mock('@/features/ops/VillageOfficers', () => ({ VillageOfficers: () => null }))
vi.mock('@/app/session', () => ({
  useSession: () => ({
    data: {
      userId: undefined,
      memberships: [
        { id: 'm1', role: 'ops', project_id: '20000000-0000-4000-8000-000000000001', village_id: null, revoked_at: null },
      ],
    },
  }),
}))
vi.mock('@/lib/drafts', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/lib/drafts')>()
  return { ...actual, indexedDbDraftStore: actual.createMemoryDraftStore() }
})

const { VillagesScreen } = await import('@/features/ops/VillagesScreen')
await import('@/i18n')

beforeEach(() => {
  useVillageCapacity.mockReset()
  mutateAsync.mockReset()
  mutateAsync.mockResolvedValue({ id: 'v1' })
  setCapacity.mockReset()
  setCapacity.mockResolvedValue({ capacity_kw: '600.00' })
  createState.isPending = false
  createState.isError = false
  createState.error = null
  createState.variables = undefined
})

const village = (over: Record<string, unknown> = {}) => ({
  id: '30000000-0000-4000-8000-000000000001',
  name: 'Ilundo',
  code: 'ILU',
  capacity_kw: 500,
  basis: 'planned',
  simultaneity_factor: '0.600',
  effective_from: '2026-01-01',
  source_note: null,
  ...over,
})

/**
 * Spec 7.9 — villages with `village_capacity`, `basis` and
 * `simultaneity_factor` shown explicitly.
 *
 * The labelling here is a product requirement, not copy preference: capacity
 * is PLANNED, never measured, and `capacity_basis` has no 'measured' value on
 * purpose.
 */
describe('VillagesScreen states', () => {
  test('loading shows a loading state', () => {
    useVillageCapacity.mockReturnValue({ isLoading: true, error: null, data: [] })
    render(<VillagesScreen />)

    expect(screen.getByTestId('villages-loading')).toBeInTheDocument()
  })

  test('an error is an error, offering retry', () => {
    useVillageCapacity.mockReturnValue({
      isLoading: false,
      error: new Error('could not reach the database'),
      data: [],
      refetch: vi.fn(),
    })
    render(<VillagesScreen />)

    expect(screen.getByTestId('error-state')).toBeInTheDocument()
  })

  test('no villages is an empty state, not an error', () => {
    useVillageCapacity.mockReturnValue({ isLoading: false, error: null, data: [] })
    render(<VillagesScreen />)

    expect(screen.getByTestId('empty-state')).toBeInTheDocument()
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })
})

describe('VillagesScreen content', () => {
  test('shows capacity, its basis and the simultaneity factor', () => {
    useVillageCapacity.mockReturnValue({ isLoading: false, error: null, data: [village()] })
    render(<VillagesScreen />)

    const table = screen.getByTestId('villages-table')
    expect(table).toHaveTextContent('Ilundo')
    expect(table).toHaveTextContent('500 kW')
    expect(screen.getByTestId('village-basis')).toHaveTextContent('Planned')
    expect(table).toHaveTextContent('0.6')
    expect(table).not.toHaveTextContent('0.600')
  })

  test('states that capacity is planned and never measured', () => {
    useVillageCapacity.mockReturnValue({ isLoading: false, error: null, data: [village()] })
    render(<VillagesScreen />)

    expect(screen.getByTestId('villages-note')).toHaveTextContent(/a planned figure, not a measurement/i)
  })

  // Village peak is not the sum of rated power, so the factor is explained
  // rather than left as a bare number.
  test('explains what the simultaneity factor is for', () => {
    useVillageCapacity.mockReturnValue({ isLoading: false, error: null, data: [village()] })
    render(<VillagesScreen />)

    expect(screen.getByText(/not all machines run at the same time/i)).toBeInTheDocument()
  })

  // v_village_energy inner-joins capacity, so a village without a current row
  // has no energy figures at all. Absent must not read as zero.
  test('a village with no capacity row shows absent figures, not zeroes', () => {
    useVillageCapacity.mockReturnValue({
      isLoading: false,
      error: null,
      data: [
        village({
          name: 'Mgama',
          capacity_kw: null,
          basis: null,
          simultaneity_factor: null,
          effective_from: null,
        }),
      ],
    })
    render(<VillagesScreen />)

    const table = screen.getByTestId('villages-table')
    expect(table).toHaveTextContent('Mgama')
    expect(table).not.toHaveTextContent(/\b0 kW/)
    expect(table).toHaveTextContent('—')
  })

  test('never labels a planned figure as measured', () => {
    useVillageCapacity.mockReturnValue({ isLoading: false, error: null, data: [village()] })
    render(<VillagesScreen />)

    expect(screen.queryByText(/measured capacity/i)).not.toBeInTheDocument()
  })
})

/**
 * Ops adds a village with its first PLANNED capacity row. One call writes
 * both, because a village with no capacity row has no energy figures and
 * drops off the Tower.
 */
describe('the village create form', () => {
  const ready = () =>
    useVillageCapacity.mockReturnValue({ isLoading: false, error: null, data: [village()] })
  const set = (testId: string, value: string) =>
    fireEvent.change(screen.getByTestId(testId), { target: { value } })
  const submit = () =>
    fireEvent.submit(screen.getByTestId('village-create-submit').closest('form')!)
  const open = () => userEvent.click(screen.getByTestId('village-create-open'))
  const fill = async () => {
    await open()
    set('village-name', 'Mlowa')
    set('village-code', 'MLW')
    set('village-capacity', '250')
  }

  test('stays collapsed until asked for', () => {
    ready()
    render(<VillagesScreen />)

    expect(screen.queryByTestId('village-create-panel')).not.toBeInTheDocument()
    expect(screen.getByTestId('village-create-open')).toHaveAttribute('aria-expanded', 'false')
  })

  test('sends the village and its first planned capacity together', async () => {
    ready()
    render(<VillagesScreen />)
    await fill()
    set('village-latitude', '-7.91')
    set('village-longitude', '35.62')
    set('village-simultaneity', '0.65')

    submit()

    expect(mutateAsync).toHaveBeenCalledTimes(1)
    expect(mutateAsync.mock.calls[0][0]).toMatchObject({
      project_id: '20000000-0000-4000-8000-000000000001',
      name: 'Mlowa',
      code: 'MLW',
      latitude: '-7.91',
      longitude: '35.62',
      capacity: { capacity_kw: '250', basis: 'planned', simultaneity_factor: '0.65' },
    })
    expect(typeof mutateAsync.mock.calls[0][0].id).toBe('string')
  })

  test('labels the capacity as planned, with its basis', async () => {
    ready()
    render(<VillagesScreen />)
    await open()

    expect(screen.getByText(/planned capacity \(kW\)/i)).toBeInTheDocument()
    expect(screen.getByTestId('village-basis-select')).toHaveTextContent('Planned')
  })

  test('an empty form reports what is missing and writes nothing', async () => {
    ready()
    render(<VillagesScreen />)
    await open()

    submit()

    expect(screen.getByTestId('village-name-error')).toBeInTheDocument()
    expect(screen.getByTestId('village-code-error')).toBeInTheDocument()
    expect(screen.getByTestId('village-capacity-error')).toBeInTheDocument()
    // QA #12: red, with how many — not a bar that turns red on the first keystroke.
    expect(screen.getByTestId('unsaved-draft-badge')).toHaveTextContent('3 fields need attention')
    expect(mutateAsync).not.toHaveBeenCalled()
  })

  test('a capacity that is not a number is refused, not dropped', async () => {
    ready()
    render(<VillagesScreen />)
    await fill()
    set('village-capacity', '25,5')

    submit()

    expect(screen.getByTestId('village-capacity-error')).toBeInTheDocument()
    expect(mutateAsync).not.toHaveBeenCalled()
  })

  test('a second submit in the same tick does not write twice', async () => {
    ready()
    render(<VillagesScreen />)
    await fill()

    submit()
    submit()

    expect(mutateAsync).toHaveBeenCalledTimes(1)
  })

  test("the API's refusal is shown as written, at the field it names", async () => {
    ready()
    createState.isError = true
    createState.error = {
      isAxiosError: true,
      response: { status: 422, data: { message: 'invalid', errors: { 'capacity.simultaneity_factor': ['must be more than 0 and at most 1'] } } },
    } as unknown as Error
    render(<VillagesScreen />)
    await open()

    expect(await screen.findByTestId('village-simultaneity-error')).toHaveTextContent('must be more than 0 and at most 1')
    expect(screen.queryByTestId('village-create-error')).not.toBeInTheDocument()
  })

  // Gap 3: "Try again" re-sends what failed, so the API sees the same id with the same body.
  test('"Try again" re-sends exactly the save that failed', async () => {
    ready()
    const sent = { id: '40000000-0000-4000-8000-000000000001', project_id: 'p', name: 'Mlowa', code: 'MLW' }
    createState.isError = true
    createState.error = Object.assign(new Error('Network Error'), { isAxiosError: true, code: 'ERR_NETWORK' })
    createState.variables = sent
    render(<VillagesScreen />)
    await open()

    expect(screen.getByTestId('village-create-error')).toHaveTextContent('No network')
    await userEvent.click(screen.getByTestId('error-retry'))
    expect(mutateAsync).toHaveBeenCalledTimes(1)
    expect(mutateAsync).toHaveBeenCalledWith(sent)
  })
})

/** A new capacity becomes the village's current one; the API keeps the old one as history. */
describe('setting a village capacity', () => {
  const set = (testId: string, value: string) =>
    fireEvent.change(screen.getByTestId(testId), { target: { value } })
  const submit = () =>
    fireEvent.submit(screen.getByTestId('village-create-submit').closest('form')!)

  test('asks for the capacity only, and sends it for that village', async () => {
    useVillageCapacity.mockReturnValue({ isLoading: false, error: null, data: [village()] })
    render(<VillagesScreen />)
    await userEvent.click(screen.getByTestId('village-set-capacity'))

    expect(screen.getByTestId('village-create-panel')).toHaveTextContent('Ilundo')
    expect(screen.queryByTestId('village-name')).not.toBeInTheDocument()
    set('village-capacity', '600')
    set('village-effective-from', '2026-11-01')
    submit()

    expect(mutateAsync).not.toHaveBeenCalled()
    expect(setCapacity).toHaveBeenCalledTimes(1)
    expect(setCapacity.mock.calls[0][0]).toEqual({
      villageId: '30000000-0000-4000-8000-000000000001',
      id: expect.stringMatching(/^[0-9a-f-]{36}$/),
      capacity: { capacity_kw: '600', basis: 'planned', simultaneity_factor: '0.6', source_note: '', effective_from: '2026-11-01' },
    })
  })

  // The id is made when the form opens; a retry after a failed save is the same capacity.
  test('a retry sends the same client id', async () => {
    useVillageCapacity.mockReturnValue({ isLoading: false, error: null, data: [village()] })
    setCapacity.mockRejectedValueOnce(new Error('offline'))
    render(<VillagesScreen />)
    await userEvent.click(screen.getByTestId('village-set-capacity'))
    set('village-capacity', '600')
    submit()
    await waitFor(() => expect(setCapacity).toHaveBeenCalledTimes(1))
    await waitFor(() => expect(screen.getByTestId('village-create-submit')).toBeEnabled())
    submit()

    await waitFor(() => expect(setCapacity).toHaveBeenCalledTimes(2))
    expect(setCapacity.mock.calls[1][0].id).toBe(setCapacity.mock.calls[0][0].id)
  })

  test('a blank capacity is asked for and nothing is sent', async () => {
    useVillageCapacity.mockReturnValue({ isLoading: false, error: null, data: [village()] })
    render(<VillagesScreen />)
    await userEvent.click(screen.getByTestId('village-set-capacity'))
    set('village-capacity', '')
    submit()

    expect(screen.getByTestId('village-capacity-error')).toBeInTheDocument()
    expect(setCapacity).not.toHaveBeenCalled()
  })
})

describe('after a save, and the capacity form', () => {
  const set = (testId: string, value: string) =>
    fireEvent.change(screen.getByTestId(testId), { target: { value } })
  const submit = () =>
    fireEvent.submit(screen.getByTestId('village-create-submit').closest('form')!)

  // QA #7: the saved form came back empty with "Required" under every field.
  test('a saved village closes the form and says so; reopening it is clean', async () => {
    useVillageCapacity.mockReturnValue({ isLoading: false, error: null, data: [village()] })
    render(<VillagesScreen />)
    await userEvent.click(screen.getByTestId('village-create-open'))
    set('village-name', 'Mlowa')
    set('village-code', 'MLW')
    set('village-capacity', '250')
    submit()

    await waitFor(() => expect(screen.queryByTestId('village-create-panel')).not.toBeInTheDocument())
    expect(screen.getByTestId('village-saved')).toHaveTextContent('Village added')
    await userEvent.click(screen.getByTestId('village-create-open'))
    expect(screen.queryByTestId('village-name-error')).not.toBeInTheDocument()
    expect(screen.queryByTestId('village-capacity-error')).not.toBeInTheDocument()
    expect(screen.queryByTestId('village-saved')).not.toBeInTheDocument()
  })

  // QA #15: one Close, not two.
  test('the add-village form has a single Close', async () => {
    useVillageCapacity.mockReturnValue({ isLoading: false, error: null, data: [village()] })
    render(<VillagesScreen />)
    await userEvent.click(screen.getByTestId('village-create-open'))

    expect(screen.getAllByRole('button', { name: /close/i })).toHaveLength(1)
  })

  // QA #22: the form opened on 1.000 whatever the village had.
  test('starts from the village’s current capacity, factor and basis', async () => {
    useVillageCapacity.mockReturnValue({
      isLoading: false, error: null,
      data: [village({ capacity_kw: 50, basis: 'nameplate', simultaneity_factor: '0.800', source_note: 'Read plate', effective_from: '2026-12-01' })],
    })
    render(<VillagesScreen />)
    await userEvent.click(screen.getByTestId('village-set-capacity'))

    await waitFor(() => expect(screen.getByTestId('village-capacity')).toHaveValue('50'))
    expect(screen.getByTestId('village-simultaneity')).toHaveValue('0.8')
    expect(screen.getByTestId('village-source-note')).toHaveValue('Read plate')
    expect(screen.getByTestId('village-effective-from')).toHaveValue('2026-12-01')
    expect(screen.getByTestId('village-basis-select')).toHaveTextContent('Nameplate')
    expect(screen.getAllByRole('button', { name: /close/i })).toHaveLength(1)
  })

  // QA #20: GPS from the phone, as on the farmer registration.
  test('"Use my current location" fills latitude and longitude', async () => {
    useVillageCapacity.mockReturnValue({ isLoading: false, error: null, data: [village()] })
    const getCurrentPosition = vi.fn((ok: PositionCallback) =>
      ok({ coords: { latitude: -7.912345678, longitude: 35.62 } } as GeolocationPosition))
    vi.stubGlobal('navigator', { ...navigator, geolocation: { getCurrentPosition } })
    try {
      render(<VillagesScreen />)
      await userEvent.click(screen.getByTestId('village-create-open'))
      expect(getCurrentPosition).not.toHaveBeenCalled()
      await userEvent.click(screen.getByTestId('village-use-location'))

      await waitFor(() => expect(screen.getByTestId('village-latitude')).toHaveValue('-7.912346'))
      expect(screen.getByTestId('village-longitude')).toHaveValue('35.620000')
    } finally {
      vi.unstubAllGlobals()
    }
  })
})

test('future figures are listed separately and require fresh confirmation after a date change', async () => {
  useVillageCapacity.mockReturnValue({ data: [village()] })
  render(<VillagesScreen />)
  await userEvent.click(screen.getByTestId('village-set-capacity'))
  await userEvent.click(screen.getByText('Capacity history and schedule'))
  expect(await screen.findByText('Scheduled')).toBeVisible()
  fireEvent.change(screen.getByTestId('village-effective-from'), { target: { value: '2099-01-01' } })
  expect(screen.getByTestId('village-create-submit')).toBeDisabled()
  await userEvent.click(screen.getByTestId('confirm-schedule'))
  expect(screen.getByTestId('village-create-submit')).toBeEnabled()
  fireEvent.change(screen.getByTestId('village-effective-from'), { target: { value: '2099-01-02' } })
  expect(screen.getByTestId('village-create-submit')).toBeDisabled()
  expect(setCapacity).not.toHaveBeenCalled()
})
