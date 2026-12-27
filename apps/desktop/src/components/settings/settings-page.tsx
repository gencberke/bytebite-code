import { useEffect, useLayoutEffect, useRef, type ReactNode } from 'react'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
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
  saveStatus?: ReactNode
  /** The current page's groups. */
  children: ReactNode
  /** A notice about an action, such as a refused save, kept in view below the page while it scrolls. */
  notice?: ReactNode
}

/**
 * The Settings tab's page in the main frame (owner, 2026-12-25): its pages at the left in
 * named groups, the current one in a column under its name. It sits on the frame's own surface; the
 * tab closes it, as Escape does.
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
  notice
}: SettingsPageProps) {
  const pageLabel = settingsDestinations.find(({ id }) => id === page)?.label
  const heading = useRef<HTMLHeadingElement>(null)
  useLayoutEffect(() => {
    if (focusOnMount) heading.current?.focus()
  }, [focusOnMount])
  const groups = settingsGroups
    .map((group) => ({ ...group, pages: group.pages.filter(({ id }) => !pages || pages.includes(id)) }))
    .filter((group) => group.pages.length)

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
          {groups.map(({ title, pages: listed }) => (
            <div key={title} role="group" aria-label={title} className="flex flex-col gap-0.5">
              <p aria-hidden="true" className="px-2 pb-1 text-xs font-medium text-sidebar-secondary-foreground">
                {title}
              </p>
              {listed.map(({ id, icon, label }) => (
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
      </aside>
      <div className="flex min-w-0 flex-1 flex-col">
        <div
          key={page}
          data-slot="settings-content"
          className="min-h-0 flex-1 overflow-y-auto tall:has-data-[slot=sticky-picture]:scroll-pt-80"
        >
          <div className="mx-auto flex max-w-196 flex-col gap-6 px-6 pt-8 pb-12 @max-4xl/settings:px-4">
            <h1 ref={heading} tabIndex={focusOnMount ? -1 : undefined} className="text-title @max-2xl/settings:sr-only">
              {pageLabel}
            </h1>
            <NativeSelect
              className="self-start @2xl/settings:hidden"
              aria-label="Settings page"
              value={page}
              onChange={(event) => {
                const next = settingsDestinations.find(({ id }) => id === event.target.value)
                if (next) onPageChange(next.id)
              }}
            >
              {groups.map(({ title, pages: listed }) => (
                <optgroup key={title} label={title}>
                  {listed.map(({ id, label }) => (
                    <option key={id} value={id}>
                      {label}
                    </option>
                  ))}
                </optgroup>
              ))}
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
