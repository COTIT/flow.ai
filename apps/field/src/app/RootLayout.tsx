import { Link, Outlet, useLocation } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { Notice } from '@sayla/ui/components/notice'

import { BrandLockup } from '@/app/BrandLockup'
import { OfflineStatus } from '@/app/OfflineStatus'
import { DemoBanner } from '@/app/DemoBanner'
import { LanguageSwitch } from '@/app/LanguageSwitch'
import { useApplyStoredLocale } from '@/app/useApplyStoredLocale'
import { SurfaceNav } from '@/app/SurfaceNav'
import { UserMenu } from '@/app/UserMenu'
import { useReportBug } from '@/components/bugReportContext'
import { BugReportProvider } from '@/components/BugReport'
import { TourButton } from '@/app/tour/TourButton'
import { TourProvider } from '@/app/tour/TourProvider'
import { activeMemberships } from '@/app/membership'
import { navItemsFor, navLayoutForSurface, navSurfaceFor } from '@/app/nav'
import { useSession } from '@/app/session'

/**
 * App shell — spec 4.1.
 *
 * Role-aware nav: farmer and officer surfaces get a bottom tab bar and are
 * mobile-first; ops gets a sidebar and is desktop-first. The layout follows the
 * CURRENT surface rather than the role set, because a user may hold several
 * roles and the active one lives in the URL.
 *
 * The header carries the supplied Ruaha Energy lockup — 26px on ops, 23px on a
 * field surface, where the header has less room and more thumb — followed by a
 * hairline divider and `360`. A skip link precedes everything: the ops sidebar
 * is six destinations to tab past otherwise.
 */
export function RootLayout() {
  const { data: session } = useSession()
  const { pathname, search } = useLocation()
  const { t } = useTranslation()
  useApplyStoredLocale()

  const memberships = activeMemberships(session?.memberships ?? [])
  // The surface whose nav to show — not always the surface of the path. An ops
  // user reading an officer record keeps the ops sidebar; see navSurfaceFor.
  const surface = navSurfaceFor(pathname, memberships)
  const layout = navLayoutForSurface(surface)
  const items = surface ? navItemsFor(surface, memberships) : []
  const signedIn = Boolean(session)
  // The ops surface is shared with a role that cannot author surveys, so the
  // tour needs to know which of the two is looking.
  const isAdmin = memberships.some((membership) => membership.role === 'admin')

  return (
    <TourProvider surface={surface} userId={session?.appUser?.id} isAdmin={isAdmin}>
      {/* Every signed-in screen, every site: testers report from where it broke. */}
      <BugReportProvider enabled={Boolean(session?.appUser)}>
        <div className="flex min-h-dvh flex-col bg-sand pl-[env(safe-area-inset-left)] pr-[env(safe-area-inset-right)] font-sans text-ink">
          <a
            href="#main"
            className="sr-only rounded-[var(--radius-control)] bg-paper px-4 py-2 font-medium text-primary-ink focus:not-sr-only focus:absolute focus:top-2 focus:left-2 focus:z-50"
            style={{ border: '1.5px solid var(--primary)' }}
          >
            {t('a11y.skipToContent')}
          </a>

          {/* Always visible, driven by VITE_DATA_MODE and never by a column. */}
          <DemoBanner />

          <header
            data-testid="global-header"
            className="flex flex-wrap items-center justify-between gap-3.5 px-3 py-3 sm:px-4 lg:px-[18px]"
            style={{ background: 'var(--paper)', borderBottom: '1px solid var(--rule)' }}
          >
            <div className="mx-auto flex w-full max-w-screen-2xl flex-row items-center gap-3.5 justify-between">
              <Link to="/">
                <BrandLockup height={layout === 'tabs' ? 23 : 26} />
              </Link>

              {/*
              Signed in: the name pill is the account menu (role, villages,
              language, sign out) at every width — Brenda #4. A signed-out
              visitor (the login screen) has no identity to fold, so the
              language switch stays directly on the row instead.
            */}
              <div data-testid="global-header-actions" className="flex min-w-0 items-center justify-end gap-2">
                {/* The tour crosses screens, so the way back to it belongs in the
                  header rather than on any one of them. Below `sm` it is in the menu. */}
                {signedIn && (
                  <div className="hidden sm:block">
                    <TourButton />
                  </div>
                )}
                {signedIn ? <UserMenu surface={surface} /> : <LanguageSwitch className="w-auto" />}
              </div>
            </div>
          </header>
          <OfflineStatus userId={session?.userId} />

          {/* Column below `lg`, so the ops sidebar becomes a strip above the
            content rather than squeezing it — QA #8. */}
          <div className="flex flex-1 flex-col lg:flex-row">
            {layout === 'sidebar' && <SurfaceNav layout={layout} items={items} />}

            {/*
            Bottom padding keeps the tab bar clear of the last row of content.
            The desktop padding is applied only where there IS no tab bar: a `lg:`
            variant beats `pb-20`, which at a desktop width left the 60px bar
            sitting on top of the register form's only submit button.
          */}
            <main
              id="main"
              className={
                layout === 'tabs'
                  ? 'min-w-0 flex-1 overflow-x-hidden p-4 pb-[calc(var(--tab-bar-height,6rem)+1rem)]'
                  : 'min-w-0 flex-1 p-4 lg:p-8 xl:p-10'
              }
            >
              <div className="mx-auto w-full min-w-0">
                {/* Set by guardResources when a switched-off feature's link was followed. */}
                {search?.notice === 'feature-off' && (
                  <div data-testid="feature-off-notice" className="mb-4">
                    <Notice variant="info" title={t('nav.featureOff')} />
                  </div>
                )}
                <Outlet />
                {layout === 'tabs' && <ReportLink />}
              </div>
            </main>
          </div>

          {layout === 'tabs' && <SurfaceNav layout={layout} items={items} />}
        </div>
      </BugReportProvider>
    </TourProvider>
  )
}

function ReportLink() {
  const report = useReportBug()
  const { t } = useTranslation()
  if (!report) return null
  return (
    <button type="button" data-bug-report data-testid="field-report" className="mt-4 min-h-11 text-sm underline underline-offset-4" onClick={report}>
      {t('bugReport.open')}
    </button>
  )
}
