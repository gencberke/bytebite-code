import { Bell, ChevronRight, MessagesSquare, Palette, Plug, SlidersHorizontal, X, type LucideIcon } from 'lucide-react'
import { useEffect, useLayoutEffect, useRef, type ReactNode } from 'react'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
import { WindowControlsInset } from '@/components/app-shell/window-controls-inset'
import { IconButton } from '@/components/ui/icon-button'
import { cn } from '@/lib/class-names'
import type { SettingsPageId } from './settings-view'

export const settingsPages: { id: SettingsPageId; label: string; icon: LucideIcon }[] = [
  { id: 'general', label: 'General', icon: SlidersHorizontal },
  { id: 'appearance', label: 'Appearance', icon: Palette },
  { id: 'session-view', label: 'Session view', icon: MessagesSquare },
  { id: 'notifications', label: 'Notifications', icon: Bell },
  { id: 'providers', label: 'Providers', icon: Plug }
]

type SettingsPageProps = {
  pageId: SettingsPageId
  pages?: SettingsPageId[]
  className?: string
  responsive?: boolean
  focusOnMount?: boolean
  onPageChange: (id: SettingsPageId) => void
  onClose: () => void
  /** The current page's groups. */
  children: ReactNode
}

/**
 * Settings as a full page in place of the sidebar and session (orca-screens.md, App shell), in
 * the shell's frame: the page list on the chrome, the page in the inset panel. The window bar
 * carries the traffic lights, then the page's name and the close button over the panel. Esc or
 * the X goes back.
 */
export function SettingsPage({
  pageId,
  pages,
  className,
  responsive = false,
  focusOnMount = false,
  onPageChange,
  onClose,
  children
}: SettingsPageProps) {
  const page = settingsPages.find((candidate) => candidate.id === pageId)
  const heading = useRef<HTMLHeadingElement>(null)
  useLayoutEffect(() => {
    // Focus the page title on entry. A keyboard-focused close icon opens its
    // tooltip, which consumes the first Escape before the page can close.
    if (focusOnMount) heading.current?.focus()
  }, [focusOnMount])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !event.defaultPrevented) onClose()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [onClose])

  return (
    <div
      data-slot="settings-page"
      className={cn('flex h-full min-h-0 flex-col bg-sidebar text-sidebar-foreground', className)}
    >
      <header data-tauri-drag-region className="flex h-bar shrink-0 items-center">
        <div
          data-tauri-drag-region
          className={cn('flex h-full w-70 shrink-0 items-center px-1.5', responsive && 'max-md:w-auto')}
        >
          <WindowControlsInset />
        </div>
        <div data-tauri-drag-region className="flex h-full min-w-0 flex-1 items-center gap-1.5 pr-2 pl-3 text-row">
          <span className="text-sidebar-secondary-foreground">Settings</span>
          <ChevronRight aria-hidden="true" className="size-3.5 shrink-0 text-sidebar-secondary-foreground" />
          <h1 ref={heading} tabIndex={focusOnMount ? -1 : undefined} className="font-medium">
            {page?.label}
          </h1>
          <div data-tauri-drag-region className="flex-1 self-stretch" />
          <IconButton label="Close settings" onClick={onClose} className="text-sidebar-secondary-foreground">
            <X />
          </IconButton>
        </div>
      </header>
      <div className={cn('flex min-h-0 flex-1', responsive && 'max-md:flex-col')}>
        <aside aria-label="Settings pages" className={cn('flex w-70 shrink-0 flex-col', responsive && 'max-md:w-full')}>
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
          <main className="surface-panel min-h-0 flex-1 overflow-y-auto text-foreground">
            <div
              className={cn(
                'mx-auto flex w-full max-w-196 flex-col gap-8 px-8 pt-6 pb-12',
                responsive && 'max-md:px-4'
              )}
            >
              {children}
            </div>
          </main>
        </div>
      </div>
    </div>
  )
}
