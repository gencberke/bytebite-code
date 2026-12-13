import {
  BarChartIcon,
  BellIcon,
  ChatsIcon,
  ChevronRightMdIcon,
  ColorThemeIcon,
  type IconComponent,
  PluginIcon,
  SettingsSliderIcon,
  XIcon
} from '@/components/ui/icons'
import { useLayoutEffect, useRef, type ReactNode } from 'react'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
import { RowButton } from '@/components/ui/row-button'
import { IconButton } from '@/components/ui/icon-button'
import { cn } from '@/lib/class-names'
import type { SettingsPageId } from './settings-view'

export const settingsPages: { id: SettingsPageId; label: string; icon: IconComponent }[] = [
  { id: 'general', label: 'General', icon: SettingsSliderIcon },
  { id: 'appearance', label: 'Appearance', icon: ColorThemeIcon },
  { id: 'session-view', label: 'Session view', icon: ChatsIcon },
  { id: 'notifications', label: 'Notifications', icon: BellIcon },
  { id: 'providers', label: 'Providers', icon: PluginIcon },
  { id: 'usage', label: 'Usage', icon: BarChartIcon }
]

type SettingsPageProps = {
  pageId: SettingsPageId
  pages?: SettingsPageId[]
  className?: string
  responsive?: boolean
  focusOnMount?: boolean
  /** The window lets the desktop through (D-59): Settings follows it, over the blurred app. */
  translucent?: boolean
  onPageChange: (id: SettingsPageId) => void
  onClose: () => void
  sections?: string[]
  saveStatus?: ReactNode
  /** The current page's groups. */
  children: ReactNode
  /** A notice about an action, such as a refused save, kept in view below the page while it scrolls. */
  notice?: ReactNode
}

/**
 * Settings in the shell's frame, shown as a window over the app (D-59, `SettingsWindow`): the
 * page list on the chrome, the page in the inset panel, and a bar with the page's name and the
 * close button. The app stays visible behind it, so every appearance change shows at once.
 */
export function SettingsPage({
  pageId,
  pages,
  className,
  responsive = false,
  focusOnMount = false,
  translucent = false,
  onPageChange,
  onClose,
  children,
  sections,
  saveStatus,
  notice
}: SettingsPageProps) {
  const page = settingsPages.find((candidate) => candidate.id === pageId)
  const content = useRef<HTMLDivElement>(null)
  const heading = useRef<HTMLHeadingElement>(null)
  useLayoutEffect(() => {
    // Focus the page title on entry. A keyboard-focused close icon opens its
    // tooltip, which consumes the first Escape before the page can close.
    if (focusOnMount) heading.current?.focus()
  }, [focusOnMount])

  function jumpToSection(title: string) {
    const group = content.current?.querySelector<HTMLElement>(`section[aria-label="${title}"]`)
    group?.focus({ preventScroll: true })
    group?.scrollIntoView({ block: 'start' })
  }

  return (
    <div
      data-slot="settings-page"
      data-translucent={translucent || undefined}
      className={cn(
        '@container/settings flex h-full min-h-0 w-full flex-col text-sidebar-foreground',
        translucent ? 'bg-sidebar/(--translucent-sidebar) backdrop-blur-xl' : 'bg-sidebar',
        className
      )}
    >
      <header className="flex h-bar shrink-0 items-center">
        <div className="flex h-full min-w-0 flex-1 items-center gap-1.5 pr-2 pl-4 text-row">
          <span className="text-sidebar-secondary-foreground">Settings</span>
          <ChevronRightMdIcon aria-hidden="true" className="size-3.5 shrink-0 text-sidebar-secondary-foreground" />
          <h1 ref={heading} tabIndex={focusOnMount ? -1 : undefined} className="font-medium">
            {page?.label}
          </h1>
          <div className="flex-1 self-stretch" />
          <IconButton label="Close settings" onClick={onClose} className="text-sidebar-secondary-foreground">
            <XIcon />
          </IconButton>
        </div>
      </header>
      <div className={cn('flex min-h-0 flex-1', responsive && '@max-2xl/settings:flex-col')}>
        <aside
          aria-label="Settings pages"
          className={cn(
            'flex w-56 shrink-0 flex-col overflow-y-auto',
            responsive && '@max-4xl/settings:w-44 @max-2xl/settings:w-full'
          )}
        >
          <nav
            className={cn(
              'flex shrink-0 flex-col gap-0.5 px-1.5 pt-2',
              responsive &&
                '@max-2xl/settings:flex-row @max-2xl/settings:overflow-x-auto @max-2xl/settings:[&>button]:w-auto @max-2xl/settings:[&>button]:shrink-0 @max-2xl/settings:pt-0 @max-2xl/settings:pb-1.5'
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
          {sections?.length ? (
            <nav
              aria-label="General sections"
              className={cn(
                'flex shrink-0 flex-col px-1.5 pt-4 pb-2',
                responsive && '@max-2xl/settings:flex-row @max-2xl/settings:overflow-x-auto @max-2xl/settings:pt-0'
              )}
            >
              <p
                className={cn(
                  'px-2 pb-1 text-xs font-medium text-sidebar-secondary-foreground',
                  responsive && '@max-2xl/settings:hidden'
                )}
              >
                In General
              </p>
              {sections.map((title) => (
                <RowButton
                  key={title}
                  variant="sidebar"
                  className="h-control-sm w-auto shrink-0 px-2 text-xs whitespace-nowrap"
                  onClick={() => jumpToSection(title)}
                >
                  {title}
                </RowButton>
              ))}
            </nav>
          ) : null}
        </aside>
        <div className={cn('flex min-h-0 min-w-0 flex-1 pr-2 pb-2', responsive && '@max-2xl/settings:pl-2')}>
          <main
            data-translucent={translucent || undefined}
            className="surface-panel flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden text-foreground"
          >
            {saveStatus ? (
              <div
                className={cn(
                  'mx-auto max-h-1/3 w-full max-w-196 shrink-0 overflow-y-auto px-8 py-2',
                  responsive && '@max-4xl/settings:px-4'
                )}
              >
                {saveStatus}
              </div>
            ) : null}
            <div key={pageId} ref={content} data-slot="settings-content" className="min-h-0 flex-1 overflow-y-auto">
              <div
                className={cn(
                  'mx-auto flex w-full max-w-196 flex-col gap-6 px-8 pb-8',
                  saveStatus ? 'pt-2' : 'pt-6',
                  responsive && '@max-4xl/settings:px-4'
                )}
              >
                {children}
              </div>
            </div>
            {notice ? (
              <div
                className={cn(
                  'mx-auto w-full max-h-1/3 max-w-196 shrink-0 overflow-y-auto px-8 pt-2 pb-4',
                  responsive && '@max-4xl/settings:px-4'
                )}
              >
                {notice}
              </div>
            ) : null}
          </main>
        </div>
      </div>
    </div>
  )
}
