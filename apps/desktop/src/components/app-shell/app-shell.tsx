import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { IconButton } from '@/components/ui/icon-button'
import { SidebarLeftIcon } from '@/components/ui/panel-icons'
import { cn } from '@/lib/class-names'
import { PanelResizeHandle } from './panel-resize-handle'
import { WindowControlsInset } from './window-controls-inset'

const SIDEBAR = { initial: 280, min: 220, max: 500 }
const RIGHT_PANEL = { initial: 480, min: 320, max: 900 }
// The conversation has 12px of composer padding on each side. At 240px its
// 216px message bar and wrapping controls still fit beside both panels.
const CONVERSATION_MIN = 240
const PANEL_INSET = 8 // pr-2, plus pl-2 when the sidebar is collapsed.

function panelLimit({ min, max }: { min: number; max: number }, available: number) {
  return Math.max(min, Math.min(max, available))
}

type AppShellProps = {
  /** The sidebar under the window bar: search, New session and the session list. */
  sidebar: ReactNode
  /** Icons at the right of the window bar over the sidebar: the view toggle and search. */
  sidebarActions?: ReactNode
  /** The window bar's tabs, over the panel. */
  tabs?: ReactNode
  /** Controls at the right end of the window bar, such as the session's actions. */
  titlebarActions?: ReactNode
  /** The panel's main area: a session view, the New session draft or the landing. */
  children: ReactNode
  /** An optional panel on the right of the panel, such as the changes. */
  rightPanel?: ReactNode
  /** The sidebar's foot. With the sidebar hidden it runs along the bottom of the window. */
  statusBar?: ReactNode
  sidebarCollapsed: boolean
  onSidebarCollapsedChange: (collapsed: boolean) => void
  /**
   * Answer 18: let the window's native material show through. The shell only stops painting
   * an opaque surface; the material itself comes from the Tauri window (U2). The sidebar setting
   * covers the whole chrome: sidebar, window bar and the margin around the panel.
   */
  translucentSidebar?: boolean
  translucentConversation?: boolean
  /** The composer as liquid glass over the transcript (main.css, `surface-glass`). */
  translucentComposer?: boolean
  /** How much shows through the translucent surfaces (main.css, Transparency presets). */
  transparency?: TransparencyLevel
  className?: string
}

export type TransparencyLevel = 'low' | 'medium' | 'high'

/**
 * The window, after Capy: everything sits on the chrome (the sidebar surface) except one inset
 * panel with rounded corners, which holds the conversation and the optional right panel. The
 * window bar runs across the top: the traffic lights, the sidebar toggle and the sidebar's own
 * icons over the sidebar, then the tabs and the session's actions over the panel. The toggle
 * stays beside the traffic lights whether the sidebar shows or not. The bar drags the window.
 */
export function AppShell({
  sidebar,
  sidebarActions,
  tabs,
  titlebarActions,
  children,
  rightPanel,
  statusBar,
  sidebarCollapsed,
  onSidebarCollapsedChange,
  translucentSidebar = false,
  translucentConversation = false,
  translucentComposer = false,
  transparency = 'medium',
  className
}: AppShellProps) {
  const body = useRef<HTMLDivElement>(null)
  const [bodyWidth, setBodyWidth] = useState<number>()
  const [preferredSidebarWidth, setSidebarWidth] = useState(SIDEBAR.initial)
  const [preferredRightWidth, setRightWidth] = useState(RIGHT_PANEL.initial)

  useLayoutEffect(() => {
    const element = body.current
    if (!element) return
    const measure = () => setBodyWidth(element.clientWidth || undefined)
    measure()
    if (typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    return () => observer.disconnect()
  }, [])

  // Keep requested widths across viewport and visibility changes. Use the same
  // available space for the rendered widths and the ranges of the separators.
  const panelSpace = (bodyWidth ?? Infinity) - CONVERSATION_MIN - PANEL_INSET * (sidebarCollapsed ? 2 : 1)
  const sidebarWidth = sidebarCollapsed
    ? 0
    : Math.min(preferredSidebarWidth, panelLimit(SIDEBAR, panelSpace - (rightPanel ? RIGHT_PANEL.min : 0)))
  const rightMax = panelLimit(RIGHT_PANEL, panelSpace - sidebarWidth)
  const rightWidth = rightPanel ? Math.min(preferredRightWidth, rightMax) : 0
  const sidebarMax = panelLimit(SIDEBAR, panelSpace - rightWidth)

  return (
    <div
      data-slot="app-shell"
      data-translucent-sidebar={translucentSidebar || undefined}
      data-translucent-conversation={translucentConversation || undefined}
      data-composer-glass={translucentComposer || undefined}
      data-transparency={
        translucentSidebar || translucentConversation || translucentComposer ? transparency : undefined
      }
      className={cn(
        'flex h-full min-h-0 flex-col text-sidebar-foreground',
        translucentSidebar ? 'bg-sidebar/(--translucent-sidebar)' : 'bg-sidebar',
        className
      )}
    >
      <header
        data-tauri-drag-region
        data-translucent={translucentSidebar || undefined}
        className="flex h-bar shrink-0 items-center"
      >
        <div
          data-tauri-drag-region
          style={sidebarCollapsed ? undefined : { width: sidebarWidth }}
          className="flex h-full shrink-0 items-center gap-0.5 px-2"
        >
          <WindowControlsInset />
          <SidebarToggle collapsed={sidebarCollapsed} onToggle={() => onSidebarCollapsedChange(!sidebarCollapsed)} />
          {sidebarCollapsed ? null : (
            <>
              <div data-tauri-drag-region className="flex-1 self-stretch" />
              {sidebarActions}
            </>
          )}
        </div>
        <div
          data-tauri-drag-region
          className={cn('flex h-full min-w-0 flex-1 items-center gap-1 pr-2', sidebarCollapsed && 'pl-1')}
        >
          {tabs ?? <div data-tauri-drag-region className="flex-1 self-stretch" />}
          {titlebarActions}
        </div>
      </header>

      <div ref={body} className="flex min-h-0 flex-1">
        {sidebarCollapsed ? null : (
          <aside
            aria-label="Sessions"
            data-translucent={translucentSidebar || undefined}
            style={{ width: sidebarWidth }}
            className="relative flex shrink-0 flex-col"
          >
            <div className="flex min-h-0 flex-1 flex-col">{sidebar}</div>
            {statusBar}
            <PanelResizeHandle
              edge="right"
              label="Resize sidebar"
              width={sidebarWidth}
              min={SIDEBAR.min}
              max={sidebarMax}
              onWidthChange={setSidebarWidth}
            />
          </aside>
        )}

        <div className={cn('flex min-w-0 flex-1 pr-2 pb-2', sidebarCollapsed && 'pl-2')}>
          <div
            data-slot="app-panel"
            data-translucent={translucentConversation || undefined}
            className="surface-panel flex min-w-0 flex-1 overflow-hidden text-foreground"
          >
            <main className="flex min-w-0 flex-1 flex-col">{children}</main>
            {rightPanel ? (
              <aside style={{ width: rightWidth }} className="relative flex shrink-0 flex-col border-l">
                <PanelResizeHandle
                  edge="left"
                  label="Resize panel"
                  width={rightWidth}
                  min={RIGHT_PANEL.min}
                  max={rightMax}
                  onWidthChange={setRightWidth}
                />
                {rightPanel}
              </aside>
            ) : null}
          </div>
        </div>
      </div>
      {sidebarCollapsed ? statusBar : null}
    </div>
  )
}

function SidebarToggle({ collapsed, onToggle }: { collapsed: boolean; onToggle: () => void }) {
  const label = collapsed ? 'Show sidebar' : 'Hide sidebar'
  return (
    <IconButton
      label={label}
      hint={<ShortcutHint id="toggle-sidebar" />}
      aria-expanded={!collapsed}
      onClick={onToggle}
      className="text-sidebar-secondary-foreground"
    >
      <SidebarLeftIcon />
    </IconButton>
  )
}
