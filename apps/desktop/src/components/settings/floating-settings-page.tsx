// Design (pending proposal, GEN-289; not approved, not wired into the app): Settings in the
// floating layout. The approved `SettingsPage` is unchanged.
import { useLayoutEffect, useRef, type ReactNode } from 'react'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
import { IconButton } from '@/components/ui/icon-button'
import { XIcon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { settingsPages } from './settings-page'
import type { SettingsPageId } from './settings-view'

type FloatingSettingsPageProps = {
  pageId: SettingsPageId
  pages?: SettingsPageId[]
  /**
   * In a narrow window the page list runs across the card's top and the page fills the card below
   * it, as `SettingsPage` does there.
   */
  responsive?: boolean
  focusOnMount?: boolean
  onPageChange: (id: SettingsPageId) => void
  onClose: () => void
  /** The current page's groups. */
  children: ReactNode
  /** A notice about an action, kept in view below the page while it scrolls. */
  notice?: ReactNode
}

/**
 * Settings as one floating card over the dimmed app, built like the sidebar card so the two read
 * as one family: the page list in a recessed strip set into the card's leading side (the rail's
 * tone), under the word Settings; the page beside it on the card itself, its name and Close in a
 * header the height of the list's. The groups keep their wells (`surface-inset`).
 */
export function FloatingSettingsPage({
  pageId,
  pages,
  responsive = false,
  focusOnMount = false,
  onPageChange,
  onClose,
  children,
  notice
}: FloatingSettingsPageProps) {
  const page = settingsPages.find((candidate) => candidate.id === pageId)
  const heading = useRef<HTMLHeadingElement>(null)
  useLayoutEffect(() => {
    // Focus the page title on entry, as SettingsPage does, so Escape reaches Settings first.
    if (focusOnMount) heading.current?.focus()
  }, [focusOnMount])

  return (
    <div
      data-slot="settings-page"
      data-frame="floating"
      className={cn(
        'flex h-full min-h-0 w-full overflow-hidden text-sidebar-foreground surface-float',
        responsive && 'max-md:flex-col'
      )}
    >
      <aside
        aria-label="Settings pages"
        className={cn('flex w-56 shrink-0 flex-col surface-recess', responsive && 'max-md:w-full max-md:pb-1.5')}
      >
        <div className="flex h-bar shrink-0 items-center pt-1 pl-4">
          <span className="text-label">Settings</span>
        </div>
        <nav
          className={cn(
            'flex flex-col gap-0.5 px-2 pt-2',
            responsive && 'max-md:flex-row max-md:overflow-x-auto max-md:pt-0'
          )}
        >
          {settingsPages
            .filter((candidate) => !pages || pages.includes(candidate.id))
            .map((candidate) => (
              <SidebarNavButton
                key={candidate.id}
                icon={candidate.icon}
                label={candidate.label}
                current={candidate.id === pageId}
                onSelect={() => onPageChange(candidate.id)}
              />
            ))}
        </nav>
      </aside>
      <main className="flex min-w-0 flex-1 flex-col text-foreground">
        <header className={cn('flex h-bar shrink-0 items-center gap-2 pt-1 pr-2 pl-8', responsive && 'max-md:pl-4')}>
          <h1 ref={heading} tabIndex={focusOnMount ? -1 : undefined} className="min-w-0 flex-1 truncate text-label">
            {page?.label}
          </h1>
          <IconButton label="Close settings" onClick={onClose} className="text-sidebar-secondary-foreground">
            <XIcon />
          </IconButton>
        </header>
        <div className="min-h-0 flex-1 overflow-y-auto">
          <div
            className={cn('mx-auto flex w-full max-w-196 flex-col gap-8 px-8 pt-4 pb-12', responsive && 'max-md:px-4')}
          >
            {children}
          </div>
        </div>
        {notice ? (
          <div className={cn('mx-auto w-full max-w-196 shrink-0 px-8 pt-2 pb-4', responsive && 'max-md:px-4')}>
            {notice}
          </div>
        ) : null}
      </main>
    </div>
  )
}
