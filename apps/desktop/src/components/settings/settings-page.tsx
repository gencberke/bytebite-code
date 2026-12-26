import { supportsWindowTransparency } from '@/lib/desktop-platform'
import { useEffect, useLayoutEffect, useRef, type ReactNode } from 'react'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
import { RowButton } from '@/components/ui/row-button'
import { NativeSelect } from '@/components/ui/native-select'
import { cn } from '@/lib/class-names'
import { settingsDestinations, settingsGroups } from './settings-destinations'
import type { SettingsPageId } from './settings-view'

type SettingsPageProps = {
  pageId: SettingsPageId
  pages?: SettingsPageId[]
  className?: string
  focusOnMount?: boolean
  onPageChange: (id: SettingsPageId) => void
  onClose: () => void
  sections?: string[]
  saveStatus?: ReactNode
  /** The current page's groups. */
  children: ReactNode
  /** A notice about an action, such as a refused save, kept in view below the page while it scrolls. */
  notice?: ReactNode
}

const defaultSections: Partial<Record<SettingsPageId, string[]>> = {
  appearance: ['Theme', 'Scene', 'Text', ...(supportsWindowTransparency ? ['Transparency'] : [])]
}

function sectionLabel(title: string) {
  if (title === 'Sessions') return 'Behavior'
  if (title === 'Archive') return 'Automatic archive'
  return title
}

/**
 * The Settings tab's page in the main frame (owner, 2026-12-25): its pages at the left, the current
 * one in a column under its name. It sits on the frame's own surface; the tab closes it, as Escape does.
 */
export function SettingsPage({
  pageId: page,
  pages,
  className,
  focusOnMount,
  onPageChange,
  onClose,
  saveStatus,
  children,
  notice,
  sections = defaultSections[page]
}: SettingsPageProps) {
  const pageLabel = settingsDestinations.find(({ id }) => id === page)?.label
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

  // Escape leaves Settings unless a menu, a dialog or a control elsewhere takes it first.
  const root = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const close = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented || event.isComposing) return
      const { target } = event
      if (target === document.body || (target instanceof Node && root.current?.contains(target))) onClose()
    }
    window.addEventListener('keydown', close)
    return () => window.removeEventListener('keydown', close)
  }, [onClose])

  return (
    <div
      ref={root}
      data-slot="settings-page"
      className={cn('@container/settings flex h-full min-h-0 w-full text-foreground', className)}
    >
      <aside
        aria-label="Settings pages"
        className="flex w-52 shrink-0 flex-col gap-4 overflow-y-auto px-2 pt-8 pb-12 @max-2xl/settings:hidden"
      >
        <nav aria-label="Pages" className="flex shrink-0 flex-col gap-4">
          {settingsGroups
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
      <div className="flex min-w-0 flex-1 flex-col">
        <div key={page} ref={content} data-slot="settings-content" className="min-h-0 flex-1 overflow-y-auto">
          <div
            className={cn(
              'mx-auto flex max-w-196 flex-col gap-6 px-6 pt-8 pb-12 @max-4xl/settings:px-4',
              '[&_[data-slot=native-select]]:max-w-full'
            )}
          >
            <h1 ref={heading} tabIndex={focusOnMount ? -1 : undefined} className="text-title @max-2xl/settings:sr-only">
              {pageLabel}
            </h1>
            <NativeSelect
              className="self-start @2xl/settings:hidden"
              aria-label={sections?.length ? 'Settings page or section' : 'Settings page'}
              value={page}
              onChange={(event) => {
                const next = settingsDestinations.find(({ id }) => id === event.target.value)
                if (next) onPageChange(next.id)
                else jumpToSection(event.target.value)
              }}
            >
              {settingsDestinations.filter(available).map(({ id, label }) => (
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
            {children}
          </div>
        </div>
        {notice && <div className="max-h-1/3 shrink-0 overflow-y-auto px-6 py-2 @max-4xl/settings:px-4">{notice}</div>}
        {saveStatus && (
          <div className="max-h-1/3 shrink-0 overflow-y-auto border-t px-6 py-2 @max-4xl/settings:px-4">
            {saveStatus}
          </div>
        )}
      </div>
    </div>
  )
}
