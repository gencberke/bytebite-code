import type { ReactNode } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { XIcon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { paneRects, type Layout, type Direction } from './session-layout'

export type PaneSlots = { tabs?: ReactNode; actions?: ReactNode; panel?: ReactNode; children: ReactNode }

export function SessionPanes({
  layout,
  focused,
  render,
  onFocus,
  preview
}: {
  layout: Layout
  focused: string
  render: (key: string) => ReactNode
  onFocus: (key: string) => void
  preview?: { key: string; direction: Direction }
}) {
  const groups = paneRects(layout)
  const minWidth = Math.max(...groups.map((p) => (320 * 100) / p.rect.width))
  const minHeight = Math.max(...groups.map((p) => (280 * 100) / p.rect.height))
  return (
    <div data-slot="session-panes" className="flex min-h-0 flex-1 overflow-auto bg-sidebar">
      <div data-slot="pane-layout" className="relative flex-1" style={{ minWidth, minHeight }}>
        {groups.map(({ key, rect }) => (
          <section
            key={key}
            data-session-pane={key}
            data-pane-active={key === focused}
            data-split-preview={preview?.key === key ? preview.direction : undefined}
            aria-label={`Session pane ${groups.findIndex((p) => p.key === key) + 1}`}
            onFocusCapture={(e) => {
              if (!(e.target as Element).closest('[data-tab-strip]')) onFocus(key)
            }}
            onPointerDownCapture={(e) => {
              if (e.button === 0 && !(e.target as Element).closest('[data-tab-strip]')) onFocus(key)
            }}
            style={{ left: rect.left + '%', top: rect.top + '%', width: rect.width + '%', height: rect.height + '%' }}
            className={cn(
              'absolute flex min-w-0 flex-col',
              rect.left > 0 && 'pl-1',
              rect.left + rect.width < 100 && 'pr-1',
              rect.top + rect.height < 100 && 'pb-1'
            )}
          >
            {render(key)}
          </section>
        ))}
      </div>
    </div>
  )
}

export function PaneFrame({ tabs, actions, panel, children, onClose }: PaneSlots & { onClose: () => void }) {
  return (
    <>
      <div className="flex h-bar shrink-0 items-center gap-1 bg-sidebar px-1 text-sidebar-foreground">
        {tabs}
        {actions}
        <IconButton label="Close pane" onClick={onClose}>
          <XIcon />
        </IconButton>
      </div>
      <div className="surface-panel @container/pane relative flex min-h-0 flex-1 overflow-hidden">
        <div
          data-slot="session-conversation"
          className="@container/panel relative flex min-h-0 min-w-0 flex-1 flex-col"
        >
          {children}
        </div>
        {panel && (
          <aside
            data-slot="side-panel"
            aria-label="Workspace"
            className="absolute inset-y-0 right-0 z-10 flex w-80 max-w-full flex-col border-l bg-panel shadow-floating @min-[38rem]/pane:static @min-[38rem]/pane:w-2/5 @min-[38rem]/pane:shadow-none"
          >
            {panel}
          </aside>
        )}
      </div>
    </>
  )
}
