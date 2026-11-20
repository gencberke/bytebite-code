import { PanelLeft } from 'lucide-react'
import { useState, type ReactNode } from 'react'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { IconButton } from '@/components/ui/icon-button'
import { cn } from '@/lib/class-names'
import { PanelResizeHandle } from './panel-resize-handle'
import { WindowControlsInset } from './window-controls-inset'

const SIDEBAR = { initial: 280, min: 220, max: 500 }
const RIGHT_PANEL = { initial: 480, min: 320, max: 900 }

type AppShellProps = {
  /** The sidebar under the window bar: search, New session and the session list. */
  sidebar: ReactNode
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
 * window bar runs across the top: the traffic lights and the sidebar toggle over the sidebar, then
 * the tabs and the session's actions over the panel. The bar drags the window.
 */
export function AppShell({
  sidebar,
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
  const [sidebarWidth, setSidebarWidth] = useState(SIDEBAR.initial)
  const [rightWidth, setRightWidth] = useState(RIGHT_PANEL.initial)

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
          className="flex h-full shrink-0 items-center gap-0.5 px-1.5"
        >
          <WindowControlsInset />
          {sidebarCollapsed ? null : <div data-tauri-drag-region className="flex-1 self-stretch" />}
          <SidebarToggle collapsed={sidebarCollapsed} onToggle={() => onSidebarCollapsedChange(!sidebarCollapsed)} />
        </div>
        <div
          data-tauri-drag-region
          className={cn('flex h-full min-w-0 flex-1 items-center gap-1 pr-2', sidebarCollapsed && 'pl-1')}
        >
          {tabs ?? <div data-tauri-drag-region className="flex-1 self-stretch" />}
          {titlebarActions}
        </div>
      </header>

      <div className="flex min-h-0 flex-1">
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
              max={SIDEBAR.max}
              onWidthChange={setSidebarWidth}
            />
          </aside>
        )}

        <div className={cn('flex min-w-0 flex-1 pr-2 pb-2', sidebarCollapsed && 'pl-2')}>
          <div
            data-slot="app-panel"
            data-translucent={translucentConversation || undefined}
            className={cn(
              'flex min-w-0 flex-1 overflow-hidden rounded-xl border text-foreground',
              translucentConversation ? 'bg-panel/(--translucent-conversation)' : 'bg-panel'
            )}
          >
            <main className="flex min-w-0 flex-1 flex-col">{children}</main>
            {rightPanel ? (
              <aside style={{ width: rightWidth }} className="relative flex shrink-0 flex-col border-l">
                <PanelResizeHandle
                  edge="left"
                  label="Resize panel"
                  width={rightWidth}
                  min={RIGHT_PANEL.min}
                  max={RIGHT_PANEL.max}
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
      <PanelLeft />
    </IconButton>
  )
}
