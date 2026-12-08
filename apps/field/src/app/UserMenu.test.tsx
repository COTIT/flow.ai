import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, test, vi } from 'vitest'

const useSession = vi.fn()

vi.mock('@/app/session', () => ({ useSession: () => useSession(), signOut: vi.fn() }))
vi.mock('@/app/LanguageSwitch', () => ({ LanguageSwitch: () => <div data-testid="language-switch" /> }))
vi.mock('@/app/tour/TourButton', () => ({ TourButton: () => null }))
vi.mock('@tanstack/react-router', () => ({ useNavigate: () => vi.fn() }))

const { UserMenu } = await import('@/app/UserMenu')
const { BugReportContext } = await import('@/components/bugReportContext')
await import('@/i18n')

const membership = (role: string, village_name: string | null) => ({
  id: `m-${role}-${village_name}`,
  role,
  village_id: village_name ? 'v' : null,
  village_name,
  person_id: null,
  workspace_id: 'w1',
  workspace_name: 'ruaha',
  display_name: 'Ruaha Energy',
})

function renderMenu(report: (() => void) | null = null) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={client}>
      <BugReportContext value={report}>
        <UserMenu />
      </BugReportContext>
    </QueryClientProvider>,
  )
}

describe('UserMenu', () => {
  test('a user without a display name still gets a working trigger, with no blank name line', async () => {
    useSession.mockReturnValue({ data: { appUser: null }, isLoading: false })
    renderMenu()

    await userEvent.click(screen.getByTestId('user-menu-trigger'))

    expect(await screen.findByTestId('user-menu-popup')).toBeInTheDocument()
    expect(screen.queryByTestId('user-menu-name')).not.toBeInTheDocument()
    expect(screen.getByTestId('language-switch')).toBeInTheDocument()
    expect(screen.getByTestId('sign-out')).toBeInTheDocument()
  })

  test('the trigger is labelled for a screen reader before it is ever opened', () => {
    useSession.mockReturnValue({ data: { appUser: { display_name: 'Asha' } }, isLoading: false })
    renderMenu()

    expect(screen.getByTestId('user-menu-trigger')).toHaveAccessibleName()
    expect(screen.queryByTestId('user-menu-popup')).not.toBeInTheDocument()
  })

  // Brenda #4: nobody could tell which role they were signed in as.
  test('the trigger names the person and their role', () => {
    useSession.mockReturnValue({
      data: { appUser: { display_name: 'Brenda Kiwelu' }, me: { memberships: [membership('admin', null)] } },
    })
    renderMenu()

    expect(screen.getByTestId('user-menu-trigger')).toHaveTextContent('Brenda Kiwelu · Administrator')
  })

  test('the menu lists every role with its village, or the whole project', async () => {
    useSession.mockReturnValue({
      data: {
        appUser: { display_name: 'Salima' },
        me: { memberships: [membership('field_officer', 'Ilundo'), membership('ops', null)] },
      },
    })
    renderMenu()
    expect(screen.getByTestId('user-menu-trigger')).toHaveTextContent('Salima · Field officer, Operations')

    await userEvent.click(screen.getByTestId('user-menu-trigger'))
    const roles = await screen.findByTestId('user-menu-roles')
    expect(roles).toHaveTextContent('Field officer · Ilundo')
    expect(roles).toHaveTextContent('Operations · Whole project')
  })

  test('Report a problem closes the menu and opens the report sheet', async () => {
    useSession.mockReturnValue({ data: { appUser: { display_name: 'Asha' } } })
    const report = vi.fn()
    renderMenu(report)

    await userEvent.click(screen.getByTestId('user-menu-trigger'))
    const item = await screen.findByTestId('user-menu-report')
    expect(item).toHaveTextContent('Report a problem')
    expect(item).toHaveAttribute('data-bug-report')
    await userEvent.click(item)

    expect(report).toHaveBeenCalledOnce()
    await vi.waitFor(() => expect(screen.queryByTestId('user-menu-popup')).not.toBeInTheDocument())
  })

  test('with no reporter (signed out), no Report a problem item is offered', async () => {
    useSession.mockReturnValue({ data: { appUser: { display_name: 'Asha' } } })
    renderMenu(null)
    await userEvent.click(screen.getByTestId('user-menu-trigger'))
    await screen.findByTestId('user-menu-popup')
    expect(screen.queryByTestId('user-menu-report')).not.toBeInTheDocument()
  })
})
