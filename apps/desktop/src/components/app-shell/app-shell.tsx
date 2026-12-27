import {
  Activity,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type Ref
} from 'react'
import type { MobileView } from './mobile-navigation'
import { Button } from '@/components/ui/button'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { IconButton } from '@/components/ui/icon-button'
import { ChevronLeftMdIcon, SidebarFloatingLeftIcon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { selectReadingText } from '@/lib/text-selection'
import { PanelResizeHandle } from './panel-resize-handle'
import { panelLimit, useElementWidth } from './panel-sizing'
import { useSidebarPeek } from './use-sidebar-peek'
import { usePanelWidth } from './window-layout'
import { useUnderWindowControls, WindowControlsArea, WindowControlsRoom } from './window-controls'
import { WindowControlsInset } from './window-controls-inset'

const SIDEBAR = { initial: 280, min: 220, max: 500 }
const RIGHT_PANEL = { initial: 480, min: 320, max: 900 }
// The conversation has 12px of composer padding on each side. At 240px its
// 216px message bar and wrapping controls still fit beside both panels.
const CONVERSATION_MIN = 240
/** Around the temporary sidebar, which rests inside the window as a card. */
const PEEK_GAP = 8
const STATUS_RAIL = 40 // A 24px icon with 8px padding on either side.

type AppShellProps = {
  shellRef?: Ref<HTMLDivElement>
  /** The sidebar under the window's controls: the app's name with view toggle and search, New session and the session list. */
  sidebar: ReactNode
  /** The tabs on the main frame's top row. Without tabs and actions the row shows only while the sidebar is hidden. */
  tabs?: ReactNode
  /** Controls at the right end of the main frame's top row, such as the session's actions. */
  titlebarActions?: ReactNode
  /** The main frame's content: a session view, the New session draft or the landing. */
  children: ReactNode
  /**
   * A page over the main frame and the side panel, such as Settings, with the tabs on its own top
   * row. Both stay laid out behind it, so a Session keeps its place, its draft and its panel.
   */
  cover?: { tabs?: ReactNode; page: ReactNode }
  /** An optional full-height panel on the right, such as the changes. */
  rightPanel?: ReactNode
  /** The sidebar's foot. Moves inside the main frame when the sidebar is hidden. */
  statusBar?: ReactNode
  mobilePage?: MobileView
  /** The phone's main tabs, under the Session list. */
  mobileTabs?: ReactNode
  onClosePanel?: () => void
  rememberLayout?: boolean
  sidebarCollapsed: boolean
  /** Fixtures can start with the pointer already at the edge. */
  defaultSidebarPeek?: boolean
  onSidebarCollapsedChange: (collapsed: boolean) => void
  /**
   * Let the window's native material show through every surface (D-59): the sidebar, the main
   * frame and the composer, which turns to glass over the transcript. The shell only stops painting opaque surfaces; the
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
 * The window: the sidebar on the chrome and the main frame beside it, each running the window's
 * full height with its own top row (after the Claude and Codex apps; owner, 2026-12-25). The
 * sidebar's row holds the traffic lights and the sidebar toggle, then Back and Forward at its
 * right edge; the main frame's holds the tabs and the session's actions. With the sidebar hidden
 * its controls stay in place, over the start of the main frame's row, so they keep focus.
 * Both rows drag the window.
 */
export function AppShell({
  shellRef,
  sidebar,
  tabs,
  titlebarActions,
  children,
  cover,
  rightPanel,
  statusBar,
  mobilePage,
  mobileTabs,
  onClosePanel,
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
  useLayoutEffect(() => {
    const shell = body.current
    if (!shell || covered) return
    const select = (event: KeyboardEvent) => selectReadingText(event, shell)
    window.addEventListener('keydown', select)
    return () => window.removeEventListener('keydown', select)
  }, [covered])
  const bodyWidth = useElementWidth(body)
  const controls = useRef<HTMLElement>(null)
  const controlsWidth = useElementWidth(controls)
  const [preferredSidebarWidth, setSidebarWidth] = usePanelWidth('sidebar', SIDEBAR, rememberLayout)
  const [preferredRightWidth, setRightWidth] = usePanelWidth('workspace', RIGHT_PANEL, rememberLayout)
  const mobile = !!mobilePage
  const showPanel = !!rightPanel && (!mobile || mobilePage === 'session')
  const drawer = mobile && showPanel
  const peek = useSidebarPeek(!mobile && sidebarCollapsed && !covered, defaultSidebarPeek)

  // A quick reversal can reuse the list and its scroll position. Activity disconnects its
  // effects immediately. A sustained collapse drops the rows, as does opening the peek.
  const [keepSidebar, setKeepSidebar] = useState(!sidebarCollapsed)
  useEffect(() => {
    if (!sidebarCollapsed || peek.open) {
      setKeepSidebar(!sidebarCollapsed)
      return
    }
    if (!keepSidebar) return
    const release = setTimeout(() => setKeepSidebar(false), 750)
    return () => clearTimeout(release)
  }, [sidebarCollapsed, peek.open, keepSidebar])

  // Keep requested widths across viewport and visibility changes. Use the same
  // available space for the rendered widths and the ranges of the separators.
  const panelSpace = (bodyWidth ?? Infinity) - CONVERSATION_MIN
  const expandedWidth = Math.min(
    preferredSidebarWidth,
    panelLimit(SIDEBAR, panelSpace - (rightPanel ? RIGHT_PANEL.min : 0))
  )
  const sidebarWidth = sidebarCollapsed ? 0 : expandedWidth
  const railWidth = sidebarCollapsed && statusBar ? STATUS_RAIL : 0
  const rightMax = panelLimit(RIGHT_PANEL, panelSpace - sidebarWidth - railWidth)
  const rightWidth = rightPanel ? Math.min(preferredRightWidth, rightMax) : 0
  const sidebarMax = panelLimit(SIDEBAR, panelSpace - rightWidth)
  // On Windows and Linux the window's own buttons lie over whichever top row reaches the right edge.
  const windowControls = useUnderWindowControls()
  const frameBar = !!(tabs || titlebarActions || sidebarCollapsed)

  return (
    <div
      ref={body}
      data-slot="app-shell"
      data-mobile-page={mobilePage}
      data-covered={covered || undefined}
      data-translucent-sidebar={translucent || undefined}
      data-composer-glass={translucent || undefined}
      className={cn(
        'relative flex h-full min-h-0 text-sidebar-foreground',
        translucent ? 'bg-chrome/(--translucent-sidebar)' : 'bg-chrome',
        className
      )}
    >
      {drawer && !cover && (
        <Button
          variant="ghost"
          aria-label="Hide side panel"
          className="absolute inset-0 z-50 h-full w-full touch-none rounded-none bg-scrim hover:bg-scrim motion-safe:active:scale-100"
          onClick={onClosePanel}
        />
      )}
      {!mobile && (
        <header
          ref={controls}
          data-tauri-drag-region
          data-color-area={sidebarCollapsed ? undefined : 'sidebar'}
          style={sidebarCollapsed ? undefined : { width: sidebarWidth }}
          className="absolute top-0 left-0 z-10 flex h-bar select-none items-center gap-0.5 px-2"
        >
          <WindowControlsInset />
          <SidebarToggle
            peeking={peek.open}
            collapsed={sidebarCollapsed}
            onToggle={() => onSidebarCollapsedChange(!sidebarCollapsed)}
          />
          {/* After Codex, Back and Forward sit at the sidebar's right edge; collapsed, beside the toggle. */}
          {sidebarCollapsed ? null : <div data-tauri-drag-region className="flex-1 self-stretch" />}
          {navigation}
        </header>
      )}
      {!mobile && sidebarCollapsed && !covered && !peek.open ? (
        <div
          aria-hidden
          data-slot="sidebar-edge"
          className="absolute top-bar bottom-0 left-0 z-50 w-2"
          onPointerEnter={peek.enter}
        >
          <span className="sidebar-handle" />
        </div>
      ) : null}
      {peek.open ? (
        <aside
          aria-label="Sessions"
          data-slot="sidebar-peek"
          data-color-area="sidebar"
          ref={peek.panel}
          onPointerLeave={peek.leave}
          style={{ width: preferredSidebarWidth + PEEK_GAP }}
          className={cn('absolute top-bar bottom-0 left-0 z-50 max-w-full', peek.withdrawn && 'pointer-events-none')}
        >
          {/* The gap belongs to the peek: a pointer resting on the window's edge has not left it. */}
          <div
            className={cn(
              'h-full pb-2 pl-2',
              'transition-transform duration-(--motion-base) ease-settle motion-reduce:transition-none starting:-translate-x-full',
              peek.withdrawn && '-translate-x-full'
            )}
          >
            <div className="floating-card flex h-full select-none overflow-hidden flex-col bg-sidebar pt-1 [&_input]:select-text">
              <div className="flex min-h-0 flex-1 flex-col">{sidebar}</div>
              {statusBar}
            </div>
          </div>
        </aside>
      ) : mobile || !sidebarCollapsed || keepSidebar ? (
        <Activity mode={sidebarCollapsed ? 'hidden' : 'visible'}>
          <aside
            aria-label={sidebarCollapsed ? undefined : 'Sessions'}
            data-translucent={translucent || undefined}
            data-color-area="sidebar"
            inert={mobile && !!cover}
            style={{ width: mobile ? undefined : expandedWidth }}
            className={cn(
              'flex shrink-0 select-none flex-col [&_input]:select-text',
              mobile ? 'absolute inset-0 z-50 bg-sidebar' : 'relative pt-bar'
            )}
          >
            <div className="flex min-h-0 flex-1 flex-col">{sidebar}</div>
            {!sidebarCollapsed && (
              <>
                {mobile ? mobileTabs : statusBar}
                {!mobile && (
                  <PanelResizeHandle
                    edge="right"
                    label="Resize sidebar"
                    width={sidebarWidth}
                    min={SIDEBAR.min}
                    max={sidebarMax}
                    onWidthChange={setSidebarWidth}
                  />
                )}
              </>
            )}
          </aside>
        </Activity>
      ) : null}

      <div
        data-slot="main-frame"
        data-translucent={translucent || undefined}
        data-covered={!!cover || undefined}
        inert={!!cover || drawer || mobilePage === 'list'}
        className={cn(
          'surface-frame flex min-w-0 flex-1 flex-col text-foreground',
          mobile && 'isolate',
          (cover || mobilePage === 'list') && 'invisible'
        )}
      >
        {frameBar ? (
          <div
            data-slot="frame-bar"
            data-tauri-drag-region
            style={!mobile && sidebarCollapsed ? { paddingLeft: controlsWidth } : undefined}
            className="flex h-bar shrink-0 select-none items-center gap-1 px-2"
          >
            {mobile && (
              <IconButton label="Back to sessions" onClick={() => onSidebarCollapsedChange(false)}>
                <ChevronLeftMdIcon />
              </IconButton>
            )}
            {(!cover && tabs) || <div data-tauri-drag-region className="flex-1 self-stretch" />}
            {titlebarActions}
            <WindowControlsArea covered={windowControls && !rightPanel}>
              <WindowControlsRoom />
            </WindowControlsArea>
          </div>
        ) : null}
        <div
          data-slot="app-panel"
          data-has-panel-status-bar={(!mobile && sidebarCollapsed && !!statusBar) || undefined}
          className="@container/panel relative flex min-h-0 min-w-0 flex-1 overflow-hidden"
        >
          <main className="flex min-h-0 min-w-0 flex-1 flex-col">
            <WindowControlsArea covered={windowControls && !rightPanel && !frameBar}>{children}</WindowControlsArea>
          </main>
          {/* Keep the narrow panel's icon rail space while its controls live in the overlay. */}
          {mobile ? null : (peek.open || cover) && sidebarCollapsed && statusBar ? (
            <div aria-hidden className="order-first hidden w-10 shrink-0 @max-[65rem]/panel:block" />
          ) : sidebarCollapsed ? (
            statusBar
          ) : null}
        </div>
      </div>
      {showPanel ? (
        <aside
          data-slot="side-panel"
          aria-label="Workspace"
          data-translucent={translucent || undefined}
          data-covered={!!cover || undefined}
          inert={!!cover}
          style={{ width: mobile ? undefined : rightWidth }}
          className={cn(
            // The conversation's own tone, so only the hairline parts them.
            mobile ? 'absolute inset-y-0 right-0 z-50 w-9/10 bg-panel shadow-floating' : 'surface-frame relative',
            'flex shrink-0 flex-col border-l text-foreground',
            cover && 'invisible'
          )}
        >
          {!mobile && (
            <PanelResizeHandle
              edge="left"
              label="Resize panel"
              width={rightWidth}
              min={RIGHT_PANEL.min}
              max={rightMax}
              onWidthChange={setRightWidth}
            />
          )}
          {rightPanel}
        </aside>
      ) : null}
      {cover ? (
        <div
          data-slot="frame-cover"
          data-translucent={translucent || undefined}
          style={{ left: mobile ? 0 : sidebarWidth }}
          className={cn('surface-frame absolute inset-y-0 right-0 flex flex-col text-foreground', mobile && 'z-50')}
        >
          {(cover.tabs || sidebarCollapsed) && (
            <div
              data-slot="frame-bar"
              data-tauri-drag-region
              style={!mobile && sidebarCollapsed ? { paddingLeft: controlsWidth } : undefined}
              className="flex h-bar shrink-0 select-none items-center gap-1 px-2"
            >
              {cover.tabs || <div data-tauri-drag-region className="flex-1 self-stretch" />}
              <WindowControlsRoom />
            </div>
          )}
          <div className="@container/panel relative flex min-h-0 min-w-0 flex-1 overflow-hidden">
            <main className="flex min-h-0 min-w-0 flex-1 flex-col">
              <WindowControlsArea covered={windowControls && !cover.tabs && !sidebarCollapsed}>
                {cover.page}
              </WindowControlsArea>
            </main>
            {!mobile && sidebarCollapsed && !peek.open ? statusBar : null}
          </div>
        </div>
      ) : null}
    </div>
  )
}

function SidebarToggle({
  collapsed,
  onToggle,
  peeking
}: {
  collapsed: boolean
  onToggle: () => void
  peeking: boolean
}) {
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
