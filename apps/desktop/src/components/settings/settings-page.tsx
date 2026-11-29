import { BarChartIcon, BellIcon, ChatsIcon, ChevronRightMdIcon, ColorThemeIcon, type IconComponent, PluginIcon, SettingsSliderIcon, XIcon } from '@/components/ui/icons'
import { useLayoutEffect, useRef, type ReactNode } from 'react'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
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
  notice
}: SettingsPageProps) {
  const page = settingsPages.find((candidate) => candidate.id === pageId)
  const heading = useRef<HTMLHeadingElement>(null)
  useLayoutEffect(() => {
    // Focus the page title on entry. A keyboard-focused close icon opens its
    // tooltip, which consumes the first Escape before the page can close.
    if (focusOnMount) heading.current?.focus()
  }, [focusOnMount])

  return (
    <div
      data-slot="settings-page"
      data-translucent={translucent || undefined}
      className={cn(
        'flex h-full min-h-0 w-full flex-col text-sidebar-foreground',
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
      <div className={cn('flex min-h-0 flex-1', responsive && 'max-md:flex-col')}>
        <aside aria-label="Settings pages" className={cn('flex w-56 shrink-0 flex-col', responsive && 'max-md:w-full')}>
          <nav
            className={cn(
              'flex flex-col gap-0.5 px-1.5 pt-2',
              responsive && 'max-md:flex-row max-md:overflow-x-auto max-md:pt-0 max-md:pb-1.5'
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
        <div className={cn('flex min-w-0 flex-1 pr-2 pb-2', responsive && 'max-md:pl-2')}>
          <main
            data-translucent={translucent || undefined}
            className="surface-panel flex min-h-0 flex-1 flex-col overflow-hidden text-foreground"
          >
            <div className="min-h-0 flex-1 overflow-y-auto">
              <div
                className={cn(
                  'mx-auto flex w-full max-w-196 flex-col gap-8 px-8 pt-6 pb-12',
                  responsive && 'max-md:px-4'
                )}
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
      </div>
    </div>
  )
}
