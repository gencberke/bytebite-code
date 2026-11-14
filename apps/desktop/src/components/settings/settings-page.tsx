import { Bell, MessagesSquare, Palette, Plug, SlidersHorizontal, X, type LucideIcon } from 'lucide-react'
import { useEffect, type ReactNode } from 'react'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
import { WindowControlsInset } from '@/components/app-shell/window-controls-inset'
import { Button } from '@/components/ui/button'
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
  footer?: ReactNode
  responsive?: boolean
  focusOnMount?: boolean
  onPageChange: (id: SettingsPageId) => void
  onClose: () => void
  /** The current page's groups. */
  children: ReactNode
}

/**
 * Settings as a full page in place of the sidebar and session (orca-screens.md, App shell):
 * a page list on the left, the page on the right. Esc or the X goes back.
 */
export function SettingsPage({
  pageId,
  pages,
  className,
  footer,
  responsive = false,
  focusOnMount = false,
  onPageChange,
  onClose,
  children
}: SettingsPageProps) {
  const page = settingsPages.find((candidate) => candidate.id === pageId)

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
      className={cn('flex h-full min-h-0 flex-col bg-background text-foreground', className)}
    >
      <div className={cn('flex min-h-0 flex-1', responsive && 'max-md:flex-col')}>
        <aside
          aria-label="Settings pages"
          className={cn(
            'flex w-70 shrink-0 flex-col border-r border-sidebar-border bg-sidebar text-sidebar-foreground',
            responsive && 'max-md:w-full max-md:border-r-0 max-md:border-b'
          )}
        >
          <header data-tauri-drag-region className="flex h-9 shrink-0 items-center px-1.5">
            <WindowControlsInset />
          </header>
          <nav
            className={cn(
              'flex flex-col gap-0.5 px-1.5',
              responsive && 'max-md:flex-row max-md:overflow-x-auto max-md:pb-1.5'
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
        <div className="flex min-w-0 flex-1 flex-col">
          <header data-tauri-drag-region className="flex h-12 shrink-0 items-center gap-2 border-b pr-3 pl-8 text-sm">
            <span className="text-muted-foreground">Settings</span>
            <span aria-hidden="true" className="text-muted-foreground">
              ›
            </span>
            <h1 className="font-medium">{page?.label}</h1>
            <div data-tauri-drag-region className="flex-1 self-stretch" />
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="Close settings"
              autoFocus={focusOnMount}
              onClick={onClose}
              className="text-muted-foreground"
            >
              <X />
            </Button>
          </header>
          <main className="min-h-0 flex-1 overflow-y-auto">
            <div
              className={cn(
                'mx-auto flex w-full max-w-196 flex-col gap-8 px-8 pt-6 pb-10',
                responsive && 'max-md:px-4'
              )}
            >
              {children}
            </div>
          </main>
        </div>
      </div>
      {footer}
    </div>
  )
}
