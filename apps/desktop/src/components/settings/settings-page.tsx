import { useLayoutEffect, useRef, type ReactNode } from 'react'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
import { RowButton } from '@/components/ui/row-button'
import { IconButton } from '@/components/ui/icon-button'
import {
  ArchiveIcon,
  BarChartIcon,
  BellIcon,
  ChatsIcon,
  ChevronRightMdIcon,
  ColorThemeIcon,
  EyeIcon,
  PluginIcon,
  SettingsSliderIcon,
  XIcon
} from '@/components/ui/icons'
import { NativeSelect } from '@/components/ui/native-select'
import { cn } from '@/lib/class-names'
import type { SettingsPageId } from './settings-view'

type SettingsPageProps = {
  pageId: SettingsPageId
  pages?: SettingsPageId[]
  className?: string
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

const groups = [
  [
    { id: 'general', label: 'General', icon: SettingsSliderIcon },
    { id: 'appearance', label: 'Appearance', icon: ColorThemeIcon },
    { id: 'notifications', label: 'Notifications', icon: BellIcon }
  ],
  [
    { id: 'sessions', label: 'Sessions', icon: ChatsIcon },
    { id: 'session-view', label: 'Transcript', icon: EyeIcon },
    { id: 'archive', label: 'Archive', icon: ArchiveIcon }
  ],
  [
    { id: 'providers', label: 'Providers', icon: PluginIcon },
    { id: 'usage', label: 'Usage', icon: BarChartIcon }
  ]
] as const
const destinations = groups.flat()

const defaultSections: Partial<Record<SettingsPageId, string[]>> = {
  appearance: ['Theme', 'Text', 'Transparency']
}

function sectionLabel(title: string) {
  if (title === 'Sessions') return 'Behavior'
  if (title === 'Archive') return 'Automatic archive'
  return title
}

export function SettingsPage({
  pageId: page,
  pages,
  className,
  focusOnMount,
  translucent,
  onPageChange,
  onClose,
  saveStatus,
  children,
  notice,
  sections = defaultSections[page]
}: SettingsPageProps) {
  const pageLabel = destinations.find(({ id }) => id === page)?.label
  const heading = useRef<HTMLHeadingElement>(null)
  useLayoutEffect(() => {
    if (focusOnMount) heading.current?.focus()
  }, [focusOnMount])
  const available = ({ id }: { id: SettingsPageId }) => !pages || pages.includes(id)
  const content = useRef<HTMLDivElement>(null)
  function jumpToSection(title: string) {
    const section = content.current?.querySelector<HTMLElement>(`section[aria-label="${title}"]`)
    section?.focus({ preventScroll: true })
    section?.scrollIntoView({ block: 'start', inline: 'nearest' })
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
      <header className="flex h-bar shrink-0 items-center gap-1.5 pr-2 pl-4 text-row">
        <span className="text-sidebar-secondary-foreground">Settings</span>
        <ChevronRightMdIcon aria-hidden="true" className="size-3.5 shrink-0 text-sidebar-secondary-foreground" />
        <h1 ref={heading} tabIndex={focusOnMount ? -1 : undefined} className="font-medium @max-2xl/settings:sr-only">
          {pageLabel}
        </h1>
        <NativeSelect
          className="max-w-44 @2xl/settings:hidden"
          aria-label={sections?.length ? 'Settings page or section' : 'Settings page'}
          value={page}
          onChange={(event) => {
            const next = destinations.find(({ id }) => id === event.target.value)
            if (next) onPageChange(next.id)
            else jumpToSection(event.target.value)
          }}
        >
          {destinations.filter(available).map(({ id, label }) => (
            <option key={id} value={id}>
              {label}
            </option>
          ))}
          {sections?.length ? (
            <optgroup label={`In ${pageLabel}`}>
              {sections.map((title) => (
                <option key={title} value={title}>
                  {sectionLabel(title)}
                </option>
              ))}
            </optgroup>
          ) : null}
        </NativeSelect>
        <IconButton label="Close settings" className="ml-auto text-sidebar-secondary-foreground" onClick={onClose}>
          <XIcon />
        </IconButton>
      </header>
      <div className="flex min-h-0 flex-1 pr-2 pb-2 @max-2xl/settings:pl-2">
        <aside
          aria-label="Settings pages"
          className="flex w-48 shrink-0 flex-col gap-4 overflow-y-auto px-1.5 py-2 @max-2xl/settings:hidden"
        >
          <nav aria-label="Pages" className="flex shrink-0 flex-col gap-4">
            {groups
              .map((group) => group.filter(available))
              .filter((group) => group.length)
              .map((group) => (
                <div key={group[0]!.id} className="flex flex-col gap-0.5">
                  {group.map(({ id, icon, label }) => (
                    <SidebarNavButton
                      key={id}
                      icon={icon}
                      label={label}
                      current={id === page}
                      onSelect={() => onPageChange(id)}
                    />
                  ))}
                </div>
              ))}
          </nav>
          {sections?.length ? (
            <nav aria-label={`${pageLabel} sections`} className="flex shrink-0 flex-col">
              <p className="px-2 pb-1 text-xs font-medium text-sidebar-secondary-foreground">In {pageLabel}</p>
              {sections.map((title) => (
                <RowButton
                  key={title}
                  variant="sidebar"
                  className="h-control-sm px-2 text-xs"
                  onClick={() => jumpToSection(title)}
                >
                  {sectionLabel(title)}
                </RowButton>
              ))}
            </nav>
          ) : null}
        </aside>
        <main
          data-translucent={translucent || undefined}
          className="surface-panel flex min-w-0 flex-1 flex-col overflow-hidden text-foreground"
        >
          <div key={page} ref={content} data-slot="settings-content" className="min-h-0 flex-1 overflow-y-auto">
            <div
              className={cn(
                'mx-auto flex max-w-196 flex-col gap-6 px-6 py-6 @max-4xl/settings:px-4',
                '[&_[data-slot=native-select]]:max-w-full'
              )}
            >
              {children}
            </div>
          </div>
          {notice && (
            <div className="max-h-1/3 shrink-0 overflow-y-auto px-6 py-2 @max-4xl/settings:px-4">{notice}</div>
          )}
          {saveStatus && (
            <div className="max-h-1/3 shrink-0 overflow-y-auto border-t px-6 py-2 @max-4xl/settings:px-4">
              {saveStatus}
            </div>
          )}
        </main>
      </div>
    </div>
  )
}
