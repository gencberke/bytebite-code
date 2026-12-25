import { useRef, useState, type ReactNode } from 'react'
import { PanelResizeHandle } from '@/components/app-shell/panel-resize-handle'
import {
  useUnderWindowControls,
  WINDOW_CONTROLS_ROOM,
  WindowControlsArea,
  WindowControlsRoom
} from '@/components/app-shell/window-controls'
import { panelLimit, useElementWidth } from '@/components/app-shell/panel-sizing'
import { ConversationCoveredContext } from '@/components/session-timeline/chat-page'
import { IconButton } from '@/components/ui/icon-button'
import { XIcon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { paneRects, type Layout } from './session-layout'

// Half a window is tight, so a pane goes below the window's own limits before it gives up either part.
// At 200px the message bar still holds Attach, the permission and model marks, and Send.
const PANE_CONVERSATION_MIN = 200
const PANE_PANEL = { initial: 240, min: 200, max: 900 }
const PANE_MIN = { width: 320, height: 280 }

export type PaneSlots = { tabs?: ReactNode; actions?: ReactNode; panel?: ReactNode; children: ReactNode }

export function SessionPanes({
  layout,
  focused,
  render,
  onFocus
}: {
  layout: Layout
  focused: string
  render: (key: string) => ReactNode
  onFocus: (key: string) => void
}) {
  const frame = useRef<HTMLDivElement>(null)
  const width = useElementWidth(frame)
  const underWindowControls = useUnderWindowControls()
  const groups = paneRects(layout)
  const minWidth = Math.max(...groups.map((p) => (PANE_MIN.width * 100) / p.rect.width))
  const minHeight = Math.max(...groups.map((p) => (PANE_MIN.height * 100) / p.rect.height))
  // Panes too narrow for the window's buttons start below them. Otherwise the row would scroll
  // under the buttons, and a click on Close pane could close the window.
  const corner = groups.find(({ rect }) => rect.top === 0 && rect.left + rect.width === 100)
  const paneWidth = ((width ?? Infinity) * (corner?.rect.width ?? 100)) / 100
  const below = underWindowControls && paneWidth < PANE_MIN.width + WINDOW_CONTROLS_ROOM
  return (
    <div ref={frame} className="flex min-h-0 min-w-0 flex-1 flex-col">
      {below && <div data-tauri-drag-region className="h-bar shrink-0" />}
      <div data-slot="session-panes" className="flex min-h-0 flex-1 overflow-auto">
        <div data-slot="pane-layout" className="relative flex-1" style={{ minWidth, minHeight }}>
          {groups.map(({ key, rect }) => (
            <section
              key={key}
              data-session-pane={key}
              data-pane-active={key === focused}
              aria-label={`Session pane ${groups.findIndex((p) => p.key === key) + 1}`}
              onFocusCapture={(e) => {
                if (!(e.target as Element).closest('[data-tab-strip]')) onFocus(key)
              }}
              onPointerDownCapture={(e) => {
                if (e.button === 0 && !(e.target as Element).closest('[data-tab-strip]')) onFocus(key)
              }}
              style={{ left: rect.left + '%', top: rect.top + '%', width: rect.width + '%', height: rect.height + '%' }}
              className={cn('absolute flex min-w-0 flex-col', rect.left > 0 && 'border-l', rect.top > 0 && 'border-t')}
            >
              <WindowControlsArea covered={underWindowControls && !below && key === corner?.key}>
                {render(key)}
              </WindowControlsArea>
            </section>
          ))}
        </div>
      </div>
    </div>
  )
}

/**
 * One pane of a split. Its side panel narrows the conversation, as the window's does. A pane too
 * narrow for both shows the panel in place of the conversation, which keeps its draft and place.
 */
export function PaneFrame({ tabs, actions, panel, children, onClose }: PaneSlots & { onClose: () => void }) {
  const body = useRef<HTMLDivElement>(null)
  const width = useElementWidth(body)
  const [preferred, setPreferred] = useState<number>()
  const room = (width ?? Infinity) - PANE_CONVERSATION_MIN
  const replaces = !!panel && room < PANE_PANEL.min
  const panelMax = panelLimit(PANE_PANEL, room)
  const panelWidth = Math.min(preferred ?? Math.max(PANE_PANEL.initial, Math.round((width ?? 0) * 0.4)), panelMax)
  return (
    <>
      <div data-tauri-drag-region className="flex h-bar shrink-0 select-none items-center gap-1 px-2">
        {tabs}
        {actions}
        <IconButton label="Close pane" onClick={onClose}>
          <XIcon />
        </IconButton>
        <WindowControlsRoom />
      </div>
      <div ref={body} className="relative flex min-h-0 flex-1 overflow-hidden">
        <div
          data-slot="session-conversation"
          inert={replaces}
          className="@container/panel relative flex min-h-0 min-w-0 flex-1 flex-col"
        >
          <ConversationCoveredContext.Provider value={replaces}>{children}</ConversationCoveredContext.Provider>
        </div>
        {panel && (
          <aside
            data-slot="side-panel"
            aria-label="Workspace"
            style={replaces ? undefined : { width: panelWidth }}
            className={cn('flex flex-col', replaces ? 'absolute inset-0 z-10 bg-panel' : 'relative shrink-0 border-l')}
          >
            {!replaces && (
              <PanelResizeHandle
                edge="left"
                label="Resize panel"
                width={panelWidth}
                min={PANE_PANEL.min}
                max={panelMax}
                onWidthChange={setPreferred}
              />
            )}
            <WindowControlsArea covered={false}>{panel}</WindowControlsArea>
          </aside>
        )}
      </div>
    </>
  )
}
