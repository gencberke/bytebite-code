import { PanelLeft } from 'lucide-react'
import { useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { cn } from '@/lib/class-names'
import { PanelResizeHandle } from './panel-resize-handle'
import { WindowControlsInset } from './window-controls-inset'

const SIDEBAR = { initial: 280, min: 220, max: 500 }
const RIGHT_PANEL = { initial: 480, min: 320, max: 900 }

type AppShellProps = {
  /** The sidebar's contents under its header. */
  sidebar: ReactNode
  /** Controls on the right of the center titlebar, such as the session's actions. */
  titlebarActions?: ReactNode
  /** The center pane: a session view or the landing. */
  children: ReactNode
  /** An optional panel on the right, such as the diff view. */
  rightPanel?: ReactNode
  statusBar?: ReactNode
  sidebarCollapsed: boolean
  onSidebarCollapsedChange: (collapsed: boolean) => void
  /**
   * Answer 18: let the window's native material show through. The shell only stops painting
   * an opaque surface; the material itself comes from the Tauri window (U2).
   */
  translucentSidebar?: boolean
  translucentConversation?: boolean
  /** How much shows through the translucent surfaces (main.css, Transparency presets). */
  transparency?: TransparencyLevel
  className?: string
}

export type TransparencyLevel = 'low' | 'medium' | 'high'

/**
 * The window: sidebar | center | optional right panel, a 36 px titlebar across the top and a
 * thin status bar along the bottom. The titlebars are drag regions for the window.
 * When the sidebar is collapsed, its header controls move onto the center titlebar.
 */
export function AppShell({
  sidebar,
  titlebarActions,
  children,
  rightPanel,
  statusBar,
  sidebarCollapsed,
  onSidebarCollapsedChange,
  translucentSidebar = false,
  translucentConversation = false,
  transparency = 'medium',
  className
}: AppShellProps) {
  const [sidebarWidth, setSidebarWidth] = useState(SIDEBAR.initial)
  const [rightWidth, setRightWidth] = useState(RIGHT_PANEL.initial)
  const toggle = (
    <SidebarToggle collapsed={sidebarCollapsed} onToggle={() => onSidebarCollapsedChange(!sidebarCollapsed)} />
  )

  return (
    <div
      data-slot="app-shell"
      data-translucent-sidebar={translucentSidebar || undefined}
      data-translucent-conversation={translucentConversation || undefined}
      data-transparency={translucentSidebar || translucentConversation ? transparency : undefined}
      className={cn(
        'flex h-full min-h-0 flex-col text-foreground',
        !translucentSidebar && !translucentConversation && 'bg-background',
        // The status bar sits on the sidebar surface, so it follows the sidebar's setting.
        translucentSidebar && '[&_[data-slot=status-bar]]:bg-sidebar/(--translucent-sidebar)',
        className
      )}
    >
      <div className="flex min-h-0 flex-1">
        {sidebarCollapsed ? null : (
          <aside
            aria-label="Sessions"
            style={{ width: sidebarWidth }}
            className={cn('relative flex shrink-0 flex-col border-r border-sidebar-border text-sidebar-foreground', translucentSidebar ? 'bg-sidebar/(--translucent-sidebar)' : 'bg-sidebar')}
          >
            <header data-tauri-drag-region className="flex h-9 shrink-0 items-center px-1.5">
              <WindowControlsInset />
              {toggle}
            </header>
            <div className="flex min-h-0 flex-1 flex-col">{sidebar}</div>
            <PanelResizeHandle edge="right" label="Resize sidebar" width={sidebarWidth} min={SIDEBAR.min} max={SIDEBAR.max} onWidthChange={setSidebarWidth} />
          </aside>
        )}

        <div className={cn('flex min-w-0 flex-1 flex-col', translucentConversation ? 'bg-chat-pane/(--translucent-conversation)' : 'bg-chat-pane')}>
          <header data-tauri-drag-region className="flex h-9 shrink-0 items-center gap-1 px-1.5">
            {sidebarCollapsed ? (
              <>
                <WindowControlsInset />
                {toggle}
              </>
            ) : null}
            <div data-tauri-drag-region className="flex-1 self-stretch" />
            {titlebarActions}
          </header>
          <main className="flex min-h-0 flex-1 flex-col">{children}</main>
        </div>

        {rightPanel ? (
          <aside style={{ width: rightWidth }} className="relative flex shrink-0 flex-col border-l border-sidebar-border bg-sidebar text-sidebar-foreground">
            <PanelResizeHandle edge="left" label="Resize panel" width={rightWidth} min={RIGHT_PANEL.min} max={RIGHT_PANEL.max} onWidthChange={setRightWidth} />
            {rightPanel}
          </aside>
        ) : null}
      </div>
      {statusBar}
    </div>
  )
}

function SidebarToggle({ collapsed, onToggle }: { collapsed: boolean; onToggle: () => void }) {
  const label = collapsed ? 'Show sidebar' : 'Hide sidebar'
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button variant="ghost" size="icon-sm" aria-label={label} aria-expanded={!collapsed} onClick={onToggle} className="size-7 text-muted-foreground">
          <PanelLeft />
        </Button>
      </TooltipTrigger>
      <TooltipContent side="bottom" sideOffset={4}>
        {label}
        <ShortcutHint id="toggle-sidebar" className="ml-2" />
      </TooltipContent>
    </Tooltip>
  )
}
