import { act, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest'

const useSurveyAdminDetail = vi.fn()
const statusMutateAsync = vi.fn()
const actionMutate = vi.fn()
const capMutate = vi.fn()
const statusState = { isPending: false, isError: false, error: null as Error | null }
const idle = { isPending: false, isError: false, isSuccess: false, error: null, reset: vi.fn() }
const updateMutateAsync = vi.fn()
const blocker = { status: 'idle' as 'idle' | 'blocked', proceed: vi.fn(), reset: vi.fn() }
let shouldBlock: (() => boolean) | undefined

vi.mock('@/features/ops/surveys/useSurveyAdmin', () => ({
  useSurveyAction: () => ({ ...idle, mutate: actionMutate }),
  useSetIncentiveCap: () => ({ ...idle, mutate: capMutate }),
  useSurveyAdminDetail: (id: string) => useSurveyAdminDetail(id),
  useUpdateSurvey: () => ({ ...idle, mutateAsync: updateMutateAsync }),
  useSetSurveyStatus: () => ({ ...idle, mutateAsync: statusMutateAsync, ...statusState }),
  useSaveQuestion: () => ({ ...idle, mutateAsync: vi.fn() }),
  useRemoveQuestion: () => ({ ...idle, mutate: vi.fn() }),
  useSwapQuestions: () => ({ ...idle, mutate: vi.fn() }),
  useSurveyResults: () => ({ isLoading: true, error: null, data: undefined }),
  useSurveyVouchers: () => ({ isLoading: false, error: null, data: [] }),
  useVoidVoucher: () => ({ ...idle, mutateAsync: vi.fn() }),
}))
vi.mock('@/features/officer/useVoucherRedeem', () => ({
  useVoucherTimeline: () => ({ isLoading: false, error: null, data: undefined }),
}))
vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => vi.fn(),
  getRouteApi: () => ({ useParams: () => ({ surveyId: '30000000-0000-4000-8000-000000000001' }) }),
  useBlocker: ({ shouldBlockFn }: { shouldBlockFn: () => boolean }) => {
    shouldBlock = shouldBlockFn
    return blocker
  },
  Link: ({ children, to, ...props }: { children: React.ReactNode; to?: string } & Record<string, unknown>) => (
    <a href={to ?? '#'} {...props}>{children}</a>
  ),
}))

const PROJECT = '20000000-0000-4000-8000-000000000001'
const session = {
  data: {
    userId: undefined as string | undefined,
    memberships: [] as Array<Record<string, unknown>>,
  },
}
vi.mock('@/app/session', () => ({ useSession: () => session }))
vi.mock('@/lib/drafts', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/lib/drafts')>()
  return { ...actual, indexedDbDraftStore: actual.createMemoryDraftStore() }
})

const { SurveyAdminDetailScreen } = await import('@/features/ops/surveys/SurveyAdminDetailScreen')
const { default: i18n } = await import('@/i18n')

const as = (role: 'admin' | 'ops') => {
  session.data.memberships = [{ id: 'm1', role, project_id: PROJECT, village_id: null, revoked_at: null }]
}

const survey = (over: Record<string, unknown> = {}) => ({
  id: '30000000-0000-4000-8000-000000000001',
  village_id: null,
  revision: 3,
  incentive_cap_minor: 500000,
  publish_blockers: [],
  title_en: 'Harvest intentions',
  title_sw: 'Nia ya mavuno',
  description_en: null,
  description_sw: null,
  reward: { minor: 500000, decimals: 2, currency: 'TZS', currency_id: 'c-tzs' },
  max_households: null,
  audit_percent: 15,
  responses: 0,
  questions: [],
  closes_at: null,
  status: 'draft',
  published_at: null,
  published_by: null,
  created_by: { id: 'u1', name: 'Amina Admin' },
  summary: null,
  closed_at: null,
  created_at: '2026-09-19T08:00:00Z',
  updated_at: '2026-09-19T08:00:00Z',
  ...over,
})

const live = () =>
  survey({ status: 'live', published_at: '2026-09-20T08:00:00Z', published_by: { id: 'u2', name: 'Juma Admin' }, closes_at: '2026-10-31T20:59:59+00:00' })

const question = {
  id: 'q1',
  position: 1,
  kind: 'yes_no',
  prompt_en: 'Do you irrigate?',
  prompt_sw: null,
  required: true,
  options: [],
}

const detail = (s = survey()) => ({
  isLoading: false,
  error: null,
  refetch: vi.fn(),
  data: { survey: s, questions: [question] },
})

test('an older response without publishing checks offers a retry and blocks edits', async () => {
  const stale = detail(survey({ publish_blockers: undefined }))
  as('admin')
  useSurveyAdminDetail.mockReturnValue(stale)
  render(<SurveyAdminDetailScreen />)
  await userEvent.click(screen.getByTestId('error-retry'))
  expect(stale.refetch).toHaveBeenCalledOnce()
  expect(screen.queryByRole('button', { name: 'Publish' })).not.toBeInTheDocument()
})

beforeEach(() => {
  actionMutate.mockReset()
  capMutate.mockReset()
  updateMutateAsync.mockReset()
  updateMutateAsync.mockResolvedValue(undefined)
  Object.assign(blocker, { status: 'idle' })
  blocker.reset.mockReset()
  blocker.proceed.mockReset()
  useSurveyAdminDetail.mockReset()
  statusMutateAsync.mockReset()
  statusMutateAsync.mockResolvedValue(undefined)
  Object.assign(statusState, { isPending: false, isError: false, error: null })
  as('ops')
  useSurveyAdminDetail.mockReturnValue(detail())
})

afterEach(async () => {
  await act(async () => {
    await i18n.changeLanguage('en')
  })
})

describe('SurveyAdminDetailScreen states', () => {
  test('reads the survey named by the route', () => {
    render(<SurveyAdminDetailScreen />)
    expect(useSurveyAdminDetail).toHaveBeenCalledWith('30000000-0000-4000-8000-000000000001')
  })

  test('loading', () => {
    useSurveyAdminDetail.mockReturnValue({ isLoading: true, error: null, data: undefined })
    render(<SurveyAdminDetailScreen />)
    expect(screen.getByTestId('survey-detail-loading')).toBeInTheDocument()
  })

  test('a failed read is an error', () => {
    useSurveyAdminDetail.mockReturnValue({ isLoading: false, error: new Error('read failed'), data: undefined, refetch: vi.fn() })
    render(<SurveyAdminDetailScreen />)
    expect(screen.getByTestId('error-state')).toHaveTextContent('read failed')
  })

  test('zero rows is not found, not an error', () => {
    useSurveyAdminDetail.mockReturnValue({ isLoading: false, error: null, data: null })
    render(<SurveyAdminDetailScreen />)
    expect(screen.getByTestId('empty-state')).toBeInTheDocument()
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })
})

describe('the header', () => {
  test('names the survey, its status, incentive and audit rate', () => {
    render(<SurveyAdminDetailScreen />)

    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Harvest intentions')
    expect(screen.getByTestId('page-header')).toContainElement(screen.getAllByTestId('status-pill')[0])
    expect(screen.getByTestId('survey-fact-reward').textContent).toMatch(/TZS\s5,000/)
    expect(screen.getByTestId('survey-fact-audit')).toHaveTextContent('15%')
    expect(screen.getByTestId('survey-created-by')).toHaveTextContent('Created by Amina Admin')
  })

  test('a published survey says who published it and when', () => {
    useSurveyAdminDetail.mockReturnValue(detail(live()))
    render(<SurveyAdminDetailScreen />)

    expect(screen.getByTestId('survey-published-by')).toHaveTextContent('Published 20 Sep 2026, 11:00 by Juma Admin')
    expect(screen.getByTestId('survey-fact-closes')).toHaveTextContent('31 Oct 2026')
  })

  test('the title is chosen by language at render', async () => {
    render(<SurveyAdminDetailScreen />)
    await act(async () => {
      await i18n.changeLanguage('sw')
    })
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Nia ya mavuno')
  })
})

describe('a draft', () => {
  test('an admin gets the editor, the questions and Publish', () => {
    as('admin')
    render(<SurveyAdminDetailScreen />)

    expect(screen.getByTestId('survey-editor')).toBeInTheDocument()
    expect(screen.getByTestId('questions-editor')).toBeInTheDocument()
    expect(screen.getByTestId('survey-publish')).toHaveTextContent('Publish')
    expect(screen.queryByTestId('survey-results')).not.toBeInTheDocument()
  })

  test('ops read it, with no authoring controls', () => {
    render(<SurveyAdminDetailScreen />)

    expect(screen.queryByTestId('survey-editor')).not.toBeInTheDocument()
    expect(screen.queryByTestId('questions-editor')).not.toBeInTheDocument()
    expect(screen.queryByTestId('survey-publish')).not.toBeInTheDocument()
    expect(screen.getByText('Only an admin can author surveys.')).toBeInTheDocument()
    expect(screen.getByTestId('question-list')).toHaveTextContent('Do you irrigate?')
  })

  test('publishing asks first, then sets it live', async () => {
    as('admin')
    render(<SurveyAdminDetailScreen />)

    await userEvent.click(screen.getByTestId('survey-publish'))
    expect(screen.getByTestId('confirm-dialog')).toHaveTextContent('Publish this survey?')
    expect(statusMutateAsync).not.toHaveBeenCalled()

    await userEvent.click(screen.getByTestId('confirm-dialog-confirm'))
    expect(statusMutateAsync).toHaveBeenCalledTimes(1)
    expect(statusMutateAsync).toHaveBeenCalledWith('live')
    await waitFor(() => expect(screen.queryByTestId('confirm-dialog')).not.toBeInTheDocument())
  })

  test('backing out publishes nothing', async () => {
    as('admin')
    render(<SurveyAdminDetailScreen />)

    await userEvent.click(screen.getByTestId('survey-publish'))
    await userEvent.click(screen.getByTestId('confirm-dialog-cancel'))

    expect(screen.queryByTestId('confirm-dialog')).not.toBeInTheDocument()
    expect(statusMutateAsync).not.toHaveBeenCalled()
  })

  // Every precondition of going live is the API's.
  test('the API refusal is shown as written', () => {
    as('admin')
    statusState.isError = true
    statusState.error = new Error('a survey needs at least one question before it goes live')
    render(<SurveyAdminDetailScreen />)

    expect(screen.getByTestId('survey-status-error')).toHaveTextContent(
      'a survey needs at least one question before it goes live',
    )
  })
})

describe('a live survey', () => {
  test('shows results and vouchers, and no editor even for an admin', () => {
    as('admin')
    useSurveyAdminDetail.mockReturnValue(detail(live()))
    render(<SurveyAdminDetailScreen />)

    expect(screen.getByTestId('survey-results')).toBeInTheDocument()
    expect(screen.getByTestId('survey-vouchers')).toBeInTheDocument()
    expect(screen.queryByTestId('survey-editor')).not.toBeInTheDocument()
    expect(screen.queryByTestId('survey-publish')).not.toBeInTheDocument()
  })

  test('an admin can close it, after confirming', async () => {
    as('admin')
    useSurveyAdminDetail.mockReturnValue(detail(live()))
    render(<SurveyAdminDetailScreen />)

    await userEvent.click(screen.getByTestId('survey-close'))
    expect(screen.getByTestId('confirm-dialog')).toHaveTextContent('Close this survey?')
    await userEvent.click(screen.getByTestId('confirm-dialog-cancel'))
    expect(statusMutateAsync).not.toHaveBeenCalled()

    await userEvent.click(screen.getByTestId('survey-close'))
    await userEvent.click(screen.getByTestId('confirm-dialog-confirm'))
    expect(statusMutateAsync).toHaveBeenCalledTimes(1)
    expect(statusMutateAsync).toHaveBeenCalledWith('closed')
  })

  test('ops see the results but cannot close it', () => {
    useSurveyAdminDetail.mockReturnValue(detail(live()))
    render(<SurveyAdminDetailScreen />)

    expect(screen.getByTestId('survey-results')).toBeInTheDocument()
    expect(screen.queryByTestId('survey-close')).not.toBeInTheDocument()
  })

  test('a closed survey offers no status change', () => {
    as('admin')
    useSurveyAdminDetail.mockReturnValue(detail(survey({ status: 'closed', published_by: { id: 'u2', name: 'Juma Admin' }, published_at: '2026-09-20T08:00:00Z' })))
    render(<SurveyAdminDetailScreen />)

    expect(screen.queryByTestId('survey-close')).not.toBeInTheDocument()
    expect(screen.queryByTestId('survey-publish')).not.toBeInTheDocument()
    expect(screen.getByTestId('survey-results')).toBeInTheDocument()
  })
})

describe('before publishing (QA #24)', () => {
  test('shows all stored blockers and accepts an explicit currency limit in minor units', async () => {
    as('admin')
    useSurveyAdminDetail.mockReturnValue(detail(survey({
      incentive_cap_minor: null, publish_blockers: ['missingCap', 'pastClosing', 'invalidCondition', 'fewOptions'],
    })))
    render(<SurveyAdminDetailScreen />)
    expect(screen.getByTestId('survey-publish')).toBeDisabled()
    expect(screen.getByTestId('publish-check-questions')).toHaveTextContent('at least two options')
    expect(screen.getByTestId('publish-check-questions')).toHaveTextContent('earlier question')
    expect(screen.getByTestId('publish-check-incentive')).toHaveTextContent('Set a workspace incentive limit')
    expect(screen.getByTestId('publish-check-closes')).toHaveTextContent('future closing date')
    const amount = screen.getByLabelText('Maximum per household (TZS)')
    const submit = screen.getByRole('button', { name: 'Save workspace limit' })
    expect(submit).toBeDisabled()
    await userEvent.type(amount, '5000')
    await userEvent.click(submit)
    expect(capMutate).toHaveBeenCalledWith(500000)
  })

  test('copy starts a separate draft and deleting requires confirmation', async () => {
    as('admin')
    render(<SurveyAdminDetailScreen />)
    await userEvent.click(screen.getByRole('button', { name: 'Copy to new draft' }))
    expect(actionMutate).toHaveBeenCalledWith('copy', expect.anything())
    await userEvent.click(screen.getByRole('button', { name: 'Delete draft' }))
    expect(screen.getByRole('alertdialog')).toHaveTextContent('Harvest intentions')
    expect(actionMutate).toHaveBeenCalledTimes(1)
    await userEvent.click(screen.getByTestId('confirm-dialog-confirm'))
    expect(actionMutate).toHaveBeenCalledWith('delete', expect.anything())
  })

  test('Publish waits for a question, and the checklist says what is missing', () => {
    as('admin')
    useSurveyAdminDetail.mockReturnValue({ ...detail(), data: { survey: survey(), questions: [] } })
    render(<SurveyAdminDetailScreen />)

    expect(screen.getByTestId('survey-publish')).toBeDisabled()
    expect(screen.getByTestId('publish-check-questions')).toHaveTextContent('Add at least one question')
    expect(screen.getByTestId('publish-check-questions')).toHaveAttribute('data-state', 'todo')
  })

  test('lists the questions, the amount with its currency and the close date', () => {
    as('admin')
    useSurveyAdminDetail.mockReturnValue(detail(survey({ closes_at: '2026-10-31T20:59:59+00:00' })))
    render(<SurveyAdminDetailScreen />)

    expect(screen.getByTestId('survey-publish')).toBeEnabled()
    expect(screen.getByTestId('publish-check-questions')).toHaveTextContent('1 question')
    expect(screen.getByTestId('publish-check-incentive')).toHaveTextContent(/TZS\s5,000 per household/)
    expect(screen.getByTestId('publish-check-closes')).toHaveTextContent('Closes 31 Oct 2026')
  })

  test('no close date is a note, not a blocker', () => {
    as('admin')
    render(<SurveyAdminDetailScreen />)
    expect(screen.getByTestId('publish-check-closes')).toHaveAttribute('data-state', 'note')
    expect(screen.getByTestId('survey-publish')).toBeEnabled()
  })
})

describe('the survey figures', () => {
  test('the total is the API\'s, in whole shillings (QA #27, #23)', () => {
    useSurveyAdminDetail.mockReturnValue(
      detail(
        survey({
          reward: { minor: 200, decimals: 0, currency: 'tzs', currency_id: 'c-tzs' },
          max_households: 50,
          total_minor: 10000,
        }),
      ),
    )
    render(<SurveyAdminDetailScreen />)

    expect(screen.getByTestId('survey-fact-reward')).toHaveTextContent(/^TZS\s200$/)
    expect(screen.getByTestId('survey-fact-total')).toHaveTextContent(/^TZS\s200 × 50 households = TZS\s10,000$/)
  })

  test('no household cap, no total', () => {
    render(<SurveyAdminDetailScreen />)
    expect(screen.queryByTestId('survey-fact-total')).not.toBeInTheDocument()
  })

  test('the audit hold is explained with the survey\'s own share (QA #26)', () => {
    useSurveyAdminDetail.mockReturnValue(detail(survey({ audit_percent: 20 })))
    render(<SurveyAdminDetailScreen />)
    expect(screen.getByTestId('survey-audit-help')).toHaveTextContent(
      '20 of every 100 vouchers, picked at random, must be paid by a supervisor in person, to catch mistakes or fraud.',
    )
  })
})

describe('one Save for the page (QA #25)', () => {
  test('there is one Save button, idle until something changes', async () => {
    as('admin')
    render(<SurveyAdminDetailScreen />)

    expect(screen.getAllByRole('button', { name: 'Save draft' })).toHaveLength(1)
    expect(screen.getByTestId('survey-save')).toBeDisabled()
    expect(shouldBlock?.()).toBe(false)

    await userEvent.type(screen.getByTestId('survey-title-en'), ' 2026')
    expect(screen.getByTestId('survey-save')).toBeEnabled()
    expect(screen.getByTestId('survey-save-bar')).toHaveTextContent('You have unsaved changes.')
    expect(screen.getByTestId('survey-publish')).toBeDisabled()
    expect(screen.getByTestId('publish-check-unsaved')).toBeInTheDocument()
    expect(shouldBlock?.()).toBe(true)

    await userEvent.click(screen.getByTestId('survey-save'))
    expect(updateMutateAsync).toHaveBeenCalledTimes(1)
    expect(updateMutateAsync.mock.calls[0][0]).toMatchObject({ title_en: 'Harvest intentions 2026' })
    await waitFor(() => expect(screen.getByTestId('survey-saved')).toHaveTextContent('Saved'))
  })

  test('a refused save does not say Saved', async () => {
    as('admin')
    updateMutateAsync.mockRejectedValue(new Error('the closing date must be in the future'))
    render(<SurveyAdminDetailScreen />)

    await userEvent.type(screen.getByTestId('survey-title-en'), ' 2026')
    await userEvent.click(screen.getByTestId('survey-save'))
    await waitFor(() => expect(screen.getByTestId('survey-save')).toBeEnabled())
    expect(screen.queryByTestId('survey-saved')).not.toBeInTheDocument()
  })

  test('leaving with unsaved changes asks first; Stay keeps the page', async () => {
    as('admin')
    blocker.status = 'blocked'
    render(<SurveyAdminDetailScreen />)

    expect(screen.getByTestId('confirm-dialog')).toHaveTextContent('Leave without saving?')
    await userEvent.click(screen.getByTestId('confirm-dialog-cancel'))
    expect(blocker.reset).toHaveBeenCalledTimes(1)
    expect(blocker.proceed).not.toHaveBeenCalled()
  })
})

describe('Preview as farmer (QA #29)', () => {
  test('shows the farmer screen in Swahili or English and saves nothing', async () => {
    as('admin')
    const instance = detail(survey({ closes_at: '2027-05-01T15:00:00Z' }))
    const followup = { ...question, kind: 'date', position: 2, id: 'q2', prompt_en: 'When?', show_if: { question_id: 'q1', value: 'yes' } }
    instance.data.questions.push(followup)
    useSurveyAdminDetail.mockReturnValue(instance)
    render(<SurveyAdminDetailScreen />)

    await userEvent.click(screen.getByTestId('survey-preview-open'))
    const preview = screen.getByTestId('survey-preview')
    expect(preview).toHaveTextContent('Nia ya mavuno')
    expect(preview).toHaveTextContent('Ndiyo')
    expect(preview).toHaveTextContent('1 Mei 2027')
    expect(preview).not.toHaveTextContent('When?')

    await userEvent.click(screen.getByTestId('survey-preview-en'))
    expect(preview).toHaveTextContent('Harvest intentions')
    expect(preview).toHaveTextContent('Do you irrigate?')
    expect(preview).toHaveTextContent('1 May 2027')
    // The rest of the app stays in its own language.
    expect(i18n.resolvedLanguage).toBe('en')

    await userEvent.click(screen.getByRole('radio', { name: 'Yes' }))
    expect(preview).toHaveTextContent('When?')
    expect(screen.getByTestId('survey-preview-submit')).toBeDisabled()
    expect(updateMutateAsync).not.toHaveBeenCalled()
    expect(statusMutateAsync).not.toHaveBeenCalled()

    await userEvent.click(screen.getByTestId('survey-preview-close'))
    expect(screen.queryByTestId('survey-preview')).not.toBeInTheDocument()
  })
})
