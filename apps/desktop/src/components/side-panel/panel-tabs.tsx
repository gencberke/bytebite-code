import { PlusIcon, XIcon } from '@/components/ui/icons'
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger } from '@/components/ui/context-menu'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { newTabTitle } from './panel-tool-wording'
import type { PanelTabView } from './panel-tabs-view'

type PanelTabsProps = {
  tabs: PanelTabView[]
  currentId: string
  onSelect: (id: string) => void
  onCloseTab: (id: string) => void
  onMoveTab?: (id: string, destinationId: string) => void
  /** "+": opens the Open page in a new tab. */
  onNewTab: () => void
  onClosePanel: () => void
  /** The current tab's own actions, before Close (Changes: Refresh). */
  actions?: ReactNode
  /**
   * How the current tab shows. `text` (chosen): full-strength text, no fill, so the panel's strip
   * stays quieter than the window's Session tabs above it. `fill`: the soft wash, drawn for comparison.
   */
  currentStyle?: 'text' | 'fill'
  /** The current tab's content. */
  children: ReactNode
}

/**
 * The side panel's one header bar. Tabs of what is open (Changes,
 * Files, one per opened file, the Open page) start it, "+" follows the last tab, and the current
 * tab's actions and the panel's Close end it. A long name shortens to the tab's cap; past that
 * the tabs scroll sideways under a fixed "+", as the Session tabs above them scroll, so every tab
 * stays one click away without an overflow menu. A tab's close button shows on the current tab,
 * and on hover and focus, as on the Session tabs.
 */
export function PanelTabs({
  tabs,
  currentId,
  onSelect,
  onCloseTab,
  onMoveTab,
  onNewTab,
  onClosePanel,
  actions,
  currentStyle = 'text',
  children
}: PanelTabsProps) {
  const strip = useRef<HTMLElement>(null)
  const dragging = useRef<string | null>(null)
  const lastFocused = useRef<HTMLElement>(null)
  const focusTab = (id?: string) => {
    requestAnimationFrame(() => {
      const buttons = Array.from(strip.current?.querySelectorAll<HTMLButtonElement>('button[data-panel-tab]') ?? [])
      const button = buttons.find((button) =>
        id ? button.dataset.panelTab === id : button.hasAttribute('aria-current')
      )
      button?.focus({ preventScroll: true })
      button?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    })
  }
  useEffect(() => {
    // The Open page can disappear under a focused tile when it opens a tab.
    if (lastFocused.current && !lastFocused.current.isConnected && document.activeElement === document.body) {
      lastFocused.current = null
      focusTab()
    }
  }, [currentId])
  // Which edges hide tabs: a scrolled edge fades, so a cut tab reads as more to reach.
  const [hidden, setHidden] = useState({ start: false, end: false })
  useEffect(() => {
    const nav = strip.current
    if (!nav) return
    const measure = () => {
      const start = nav.scrollLeft > 1
      const end = nav.scrollLeft + nav.clientWidth < nav.scrollWidth - 1
      setHidden((previous) => (previous.start === start && previous.end === end ? previous : { start, end }))
    }
    measure()
    nav.addEventListener('scroll', measure, { passive: true })
    const observer = new ResizeObserver(measure)
    observer.observe(nav)
    return () => {
      nav.removeEventListener('scroll', measure)
      observer.disconnect()
    }
  }, [tabs.length, currentId])
  return (
    <div
      data-slot="panel-tabs"
      className="flex min-h-0 flex-1 flex-col"
      onFocus={(event) => {
        lastFocused.current = event.target
      }}
    >
      <header data-tauri-drag-region className="flex h-bar shrink-0 items-center gap-1 pr-1.5 pl-1">
        <nav
          ref={strip}
          aria-label="Side panel tabs"
          className={cn(
            'flex min-w-0 items-center gap-0.5 self-stretch overflow-x-auto',
            hidden.start && 'mask-l-from-90%',
            hidden.end && 'mask-r-from-90%'
          )}
        >
          {tabs.map((tab, index) => (
            <PanelTab
              key={tab.id}
              tab={tab}
              current={tab.id === currentId}
              style={currentStyle}
              onSelect={() => onSelect(tab.id)}
              onClose={(restoreFocus) => {
                onCloseTab(tab.id)
                if (restoreFocus || tab.id === currentId) focusTab()
              }}
              left={onMoveTab ? tabs[index - 1]?.id : undefined}
              right={onMoveTab ? tabs[index + 1]?.id : undefined}
              onMove={(destination) => {
                onMoveTab?.(tab.id, destination)
                focusTab(tab.id)
              }}
              drag={
                onMoveTab
                  ? {
                      start: (transfer) => {
                        dragging.current = tab.id
                        transfer.effectAllowed = 'move'
                        transfer.setData('application/x-sphyrna-panel-tab', tab.id)
                      },
                      end: () => {
                        dragging.current = null
                      },
                      acceptsDrop: () => dragging.current !== null && dragging.current !== tab.id,
                      drop: () => {
                        const id = dragging.current
                        dragging.current = null
                        if (id) onMoveTab(id, tab.id)
                      }
                    }
                  : undefined
              }
            />
          ))}
        </nav>
        {/* After the last tab, and still in reach when the strip scrolls. */}
        <IconButton size="sm" label={newTabTitle} onClick={onNewTab} className="shrink-0 text-muted-foreground">
          <PlusIcon />
        </IconButton>
        <div data-tauri-drag-region className="min-w-2 flex-1 self-stretch" />
        {actions}
        <IconButton size="sm" label="Close side panel" onClick={onClosePanel} className="text-muted-foreground">
          <XIcon />
        </IconButton>
      </header>
      <div data-slot="panel-tab-body" className="flex min-h-0 flex-1 flex-col">
        {children}
      </div>
    </div>
  )
}

function PanelTab({
  tab,
  current,
  style,
  onSelect,
  onClose,
  left,
  right,
  onMove,
  drag
}: {
  tab: PanelTabView
  current: boolean
  style: 'text' | 'fill'
  onSelect: () => void
  onClose: (restoreFocus: boolean) => void
  left?: string
  right?: string
  onMove: (destination: string) => void
  drag?: {
    start: (transfer: DataTransfer) => void
    end: () => void
    acceptsDrop: () => boolean
    drop: () => void
  }
}) {
  const count = tab.kind === 'changes' && tab.files ? tab.files : undefined
  const element = useRef<HTMLDivElement>(null)
  // The current tab stays in view when the strip scrolls.
  useEffect(() => {
    if (current) element.current?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }, [current])
  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>
        <div
          ref={element}
          draggable={Boolean(drag)}
          onDragStart={(event) => drag?.start(event.dataTransfer)}
          onDragEnd={drag?.end}
          onDragOver={(event) => {
            if (!drag?.acceptsDrop()) return
            event.preventDefault()
            event.dataTransfer.dropEffect = 'move'
          }}
          onDrop={(event) => {
            if (!drag?.acceptsDrop()) return
            event.preventDefault()
            drag.drop()
          }}
          onAuxClick={(event) => {
            if (event.button !== 1) return
            event.preventDefault()
            onClose(false)
          }}
          data-slot="panel-tab"
          data-current={current ? 'true' : undefined}
          className={cn(
            'group/tab relative flex h-control-sm max-w-36 shrink-0 items-center rounded-md transition-control',
            current ? 'text-foreground' : 'text-muted-foreground can-hover:hover:text-foreground',
            style === 'fill' && (current ? 'bg-accent' : 'can-hover:hover:bg-accent')
          )}
        >
          <RowButton
            variant="quiet"
            data-panel-tab={tab.id}
            onFocus={() => element.current?.scrollIntoView({ block: 'nearest', inline: 'nearest' })}
            onKeyDown={(event) => {
              if (!event.altKey || !event.shiftKey) return
              const destination = event.key === 'ArrowLeft' ? left : event.key === 'ArrowRight' ? right : undefined
              if (!destination) return
              event.preventDefault()
              onMove(destination)
            }}
            aria-current={current ? 'page' : undefined}
            title={tab.kind === 'file' ? tab.path : undefined}
            aria-label={count ? `${tab.title}, ${count === 1 ? '1 file' : `${count} files`}` : undefined}
            onClick={onSelect}
            // Room for the close button stays reserved, so tabs do not shift when it shows.
            className="h-full gap-1.5 pr-6 pl-2 text-row"
          >
            <span className="min-w-0 truncate">{tab.title}</span>
            {count ? (
              <span aria-hidden="true" className="shrink-0 text-xs text-muted-foreground tabular-nums">
                {count}
              </span>
            ) : null}
          </RowButton>
          <IconButton
            size="2xs"
            label={`Close ${tab.title}`}
            tooltip="Close tab"
            onClick={(event) => onClose(event.detail === 0)}
            className="absolute right-1 can-hover:opacity-0 can-hover:group-hover/tab:opacity-100 can-hover:group-focus-within/tab:opacity-100 can-hover:group-data-[current=true]/tab:opacity-100"
          >
            <XIcon />
          </IconButton>
        </div>
      </ContextMenuTrigger>
      <ContextMenuContent data-panel-tab-menu>
        <ContextMenuItem onSelect={() => onClose(true)}>Close</ContextMenuItem>
        {drag ? (
          <>
            <ContextMenuItem disabled={!left} onSelect={() => left && onMove(left)}>
              Move left
            </ContextMenuItem>
            <ContextMenuItem disabled={!right} onSelect={() => right && onMove(right)}>
              Move right
            </ContextMenuItem>
          </>
        ) : null}
      </ContextMenuContent>
    </ContextMenu>
  )
}
