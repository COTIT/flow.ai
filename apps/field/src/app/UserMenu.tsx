import { Popover as PopoverPrimitive } from '@base-ui/react/popover'
import { ChevronDown, User } from 'lucide-react'
import { useState } from 'react'
import { useTranslation } from 'react-i18next'

import { AskFlow } from '@sayla/ui/components/ask-flow'
import { sessionStore } from '@sayla/api-client/session'
import { LanguageSwitch } from '@/app/LanguageSwitch'
import { SignOutButton } from '@/app/SignOutButton'
import { useSession } from '@/app/session'
import { TourButton } from '@/app/tour/TourButton'
import { useReportBug } from '@/components/bugReportContext'

/**
 * The header's account menu, at every width (Brenda #4): the trigger is the name pill and says
 * which role is signed in ("Brenda Kiwelu · Administrator"); the menu lists each role with its
 * village, then language, Report a problem and sign out. The tour restart is on the header row
 * from `sm`, so the menu carries it only below that.
 */
export function UserMenu() {
  const { t } = useTranslation()
  const { data: session } = useSession()
  const report = useReportBug()
  const [open, setOpen] = useState(false)

  const name = session?.appUser?.display_name
  const memberships = session?.me?.memberships ?? []
  const roles = [...new Set(memberships.map((m) => t(`role.${m.role}`)))].join(', ')
  const label = [name, roles].filter(Boolean).join(' · ')

  return (
    <PopoverPrimitive.Root open={open} onOpenChange={setOpen}>
      <PopoverPrimitive.Trigger
        data-testid="user-menu-trigger"
        className="inline-flex min-h-11 min-w-11 max-w-[min(22rem,62vw)] items-center justify-center gap-2 rounded-full border-[1.5px] border-rule-2 bg-paper px-3 text-sm font-medium text-ink-2 outline-none focus-visible:ring-2 focus-visible:ring-primary"
      >
        <User aria-hidden size={18} strokeWidth={2} className="shrink-0" />
        <span data-testid="current-user" className="truncate">
          {label || t('nav.userMenu')}
        </span>
        <ChevronDown aria-hidden size={16} strokeWidth={2} className="shrink-0" />
      </PopoverPrimitive.Trigger>
      <PopoverPrimitive.Portal>
        <PopoverPrimitive.Positioner side="bottom" align="end" sideOffset={8} className="z-40">
          <PopoverPrimitive.Popup
            data-testid="user-menu-popup"
            className="flex w-72 max-w-[calc(100vw-1.5rem)] flex-col gap-3 rounded-[var(--radius-control)] border border-rule-2 bg-paper p-3 text-sm text-ink"
          >
            {name && (
              <span data-testid="user-menu-name" className="font-medium text-ink">
                {name}
              </span>
            )}
            {memberships.length > 0 && (
              <ul data-testid="user-menu-roles" className="flex flex-col gap-1 text-ink-2">
                {memberships.map((m) => (
                  <li key={m.id}>
                    {t(`role.${m.role}`)} · {m.village_name ?? t('selectRole.wholeProject')}
                  </li>
                ))}
              </ul>
            )}
            <LanguageSwitch className="w-full" />
            <div className="sm:hidden">
              <TourButton />
            </div>
            {report && (
              <button
                type="button"
                data-bug-report
                data-testid="user-menu-report"
                onClick={() => {
                  setOpen(false)
                  report()
                }}
                className="min-h-11 text-left font-medium text-ink-2 underline underline-offset-4"
              >
                {t('bugReport.open')}
              </button>
            )}
            <AskFlow app="field" path={window.location.pathname} workspace={sessionStore.getState().workspaceId} label={t('nav.askFlow')} hint={t('nav.opensNewTab')} />
            <SignOutButton className="w-full" />
          </PopoverPrimitive.Popup>
        </PopoverPrimitive.Positioner>
      </PopoverPrimitive.Portal>
    </PopoverPrimitive.Root>
  )
}
