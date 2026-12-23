import { useImperativeHandle, useLayoutEffect, useRef, useState, type ReactNode, type Ref } from 'react'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { IconButton } from '@/components/ui/icon-button'
import { SidebarFloatingLeftIcon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { PanelResizeHandle } from './panel-resize-handle'
import { useSidebarPeek } from './use-sidebar-peek'
import { usePanelWidth } from './window-layout'
import { WindowControlsInset } from './window-controls-inset'

const SIDEBAR = { initial: 280, min: 220, max: 500 }
const RIGHT_PANEL = { initial: 480, min: 320, max: 900 }
// The conversation has 12px of composer padding on each side. At 240px its
// 216px message bar and wrapping controls still fit beside both panels.
const CONVERSATION_MIN = 240
const STATUS_RAIL = 40 // A 24px icon with 8px padding on either side.
const PANEL_INSET = 8 // pr-2, plus pl-2 when the sidebar is collapsed.

function panelLimit({ min, max }: { min: number; max: number }, available: number) {
  return Math.max(min, Math.min(max, available))
}

type AppShellProps = {
  shellRef?: Ref<HTMLDivElement>
  /** The sidebar under the window bar: the app's name with view toggle and search, New session and the session list. */
  sidebar: ReactNode
  /** The window bar's tabs, over the panel. */
  tabs?: ReactNode
  /** Controls at the right end of the window bar, such as the session's actions. */
  titlebarActions?: ReactNode
  /** The panel's main area: a session view, the New session draft or the landing. */
  children: ReactNode
  /** An optional full-height panel on the right, such as the changes. */
  rightPanel?: ReactNode
  /** The sidebar's foot. Moves inside the main panel when the sidebar is hidden. */
  statusBar?: ReactNode
  rememberLayout?: boolean
  sidebarCollapsed: boolean
  /** Fixtures can start with the pointer already at the edge. */
  defaultSidebarPeek?: boolean
  onSidebarCollapsedChange: (collapsed: boolean) => void
  /**
   * Let the window's native material show through every surface (D-59): the chrome (sidebar,
   * window bar and the margin around the panel), the conversation panel and the composer, which
   * turns to glass over the transcript. The shell only stops painting opaque surfaces; the
   * material itself comes from the Tauri window.
   */
  translucent?: boolean
  /** A modal covers the shell (Settings, dialog, preview); background animations pause. */
  covered?: boolean
  /** Back and Forward (D-59): at the sidebar's right edge, or beside the toggle while it is hidden. */
  navigation?: ReactNode
  className?: string
}

/**
 * The window, after Capy: everything sits on the chrome (the sidebar surface) except one inset
 * panel with rounded corners, which holds the conversation. The
 * window bar runs across the top: the traffic lights and the sidebar toggle, then Back and Forward
 * at the sidebar's right edge, then the tabs and the session's actions over the panel. The toggle
 * stays beside the traffic lights whether the sidebar shows or not; Back and Forward join it while
 * the sidebar is hidden. The bar drags the window.
 */
export function AppShell({
  shellRef,
  sidebar,
  tabs,
  titlebarActions,
  children,
  rightPanel,
  statusBar,
  rememberLayout = false,
  sidebarCollapsed,
  defaultSidebarPeek,
  onSidebarCollapsedChange,
  translucent = false,
  covered = false,
  navigation,
  className
}: AppShellProps) {
  const body = useRef<HTMLDivElement>(null)
  useImperativeHandle(shellRef, () => body.current!, [])
  const [bodyWidth, setBodyWidth] = useState<number>()
  const [preferredSidebarWidth, setSidebarWidth] = usePanelWidth('sidebar', SIDEBAR, rememberLayout)
  const [preferredRightWidth, setRightWidth] = usePanelWidth('workspace', RIGHT_PANEL, rememberLayout)
  const peek = useSidebarPeek(sidebarCollapsed && !covered, defaultSidebarPeek)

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
  const railWidth = sidebarCollapsed && statusBar ? STATUS_RAIL : 0
  const rightMax = panelLimit(RIGHT_PANEL, panelSpace - sidebarWidth - railWidth)
  const rightWidth = rightPanel ? Math.min(preferredRightWidth, rightMax) : 0
  const sidebarMax = panelLimit(SIDEBAR, panelSpace - rightWidth)

  return (
    <div
      ref={body}
      data-slot="app-shell"
      data-covered={covered || undefined}
      data-translucent-sidebar={translucent || undefined}
      data-composer-glass={translucent || undefined}
      className={cn(
        'flex h-full min-h-0 text-sidebar-foreground',
        translucent ? 'bg-sidebar/(--translucent-sidebar)' : 'bg-sidebar',
        className
      )}
    >
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <header
          data-tauri-drag-region
          data-translucent={translucent || undefined}
          className="flex h-bar shrink-0 select-none items-center"
        >
          <div
            data-tauri-drag-region
            style={sidebarCollapsed ? undefined : { width: sidebarWidth }}
            className="flex h-full shrink-0 items-center gap-0.5 px-2"
          >
            <WindowControlsInset />
            <SidebarToggle peeking={peek.open} collapsed={sidebarCollapsed} onToggle={() => onSidebarCollapsedChange(!sidebarCollapsed)} />
            {/* After Codex, Back and Forward sit at the sidebar's right edge; collapsed, beside the toggle. */}
            {sidebarCollapsed ? null : <div data-tauri-drag-region className="flex-1 self-stretch" />}
            {navigation}
          </div>
          <div
            data-tauri-drag-region
            className={cn('flex h-full min-w-0 flex-1 items-center gap-1 pr-2', sidebarCollapsed && 'pl-1')}
          >
            {tabs ?? <div data-tauri-drag-region className="flex-1 self-stretch" />}
            {titlebarActions}
          </div>
        </header>

        <div className="relative flex min-h-0 flex-1">
          {sidebarCollapsed && !covered && !peek.open ? (
            <div
              aria-hidden
              data-slot="sidebar-edge"
              className="absolute inset-y-0 left-0 z-50 w-2"
              onPointerEnter={peek.enter}
            />
          ) : null}
          {peek.open ? (
            <aside
              aria-label="Sessions"
              data-slot="sidebar-peek"
              ref={peek.panel}
              onPointerLeave={peek.leave}
              style={{ width: preferredSidebarWidth }}
              className={cn('absolute inset-y-0 left-0 z-50 max-w-full', peek.withdrawn && 'pointer-events-none')}
            >
              <div
                className={cn(
                  'flex h-full select-none flex-col rounded-r-lg bg-sidebar shadow-floating [&_input]:select-text',
                  'transition-transform duration-(--motion-base) ease-settle motion-reduce:transition-none starting:-translate-x-full',
                  peek.withdrawn && '-translate-x-full'
                )}
              >
                <div className="flex min-h-0 flex-1 flex-col">{sidebar}</div>
                {statusBar}
              </div>
            </aside>
          ) : sidebarCollapsed ? null : (
            <aside
              aria-label="Sessions"
              data-translucent={translucent || undefined}
              style={{ width: sidebarWidth }}
              className="relative flex shrink-0 select-none flex-col [&_input]:select-text"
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
              data-translucent={translucent || undefined}
              className="surface-panel @container/panel relative flex min-w-0 flex-1 overflow-hidden text-foreground"
            >
              <main className="flex min-h-0 min-w-0 flex-1 flex-col">{children}</main>
              {/* Keep the narrow panel's icon rail space while its controls live in the overlay. */}
              {peek.open && statusBar ? (
                <div aria-hidden className="order-first hidden w-10 shrink-0 @max-[65rem]/panel:block" />
              ) : sidebarCollapsed ? (
                statusBar
              ) : null}
            </div>
          </div>
        </div>
      </div>
      {rightPanel ? (
        <aside
          data-slot="side-panel"
          aria-label="Workspace"
          data-translucent={translucent || undefined}
          style={{ width: rightWidth }}
          className="relative flex shrink-0 flex-col border-l has-[[data-panel-tab=subagents][aria-current]]:border-transparent"
        >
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
  )
}

function SidebarToggle({ collapsed, onToggle, peeking }: { collapsed: boolean; onToggle: () => void; peeking: boolean }) {
  const [hintOpen, setHintOpen] = useState(false)
  useLayoutEffect(() => {
    if (peeking) setHintOpen(false)
  }, [peeking])
  const label = collapsed ? 'Show sidebar' : 'Hide sidebar'
  return (
    <IconButton
      label={label}
      hint={<ShortcutHint id="toggle-sidebar" />}
      tooltipOpen={!peeking && hintOpen}
      onTooltipOpenChange={(open) => setHintOpen(!peeking && open)}
      aria-expanded={!collapsed}
      onClick={onToggle}
      className="text-sidebar-secondary-foreground"
    >
      <SidebarFloatingLeftIcon />
    </IconButton>
  )
}
