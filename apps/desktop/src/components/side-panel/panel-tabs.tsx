import {
  CheckLgIcon,
  ChevronDownMdIcon,
  FoldersIcon,
  CompareIcon,
  RobotIcon,
  ChatsIcon,
  PlusIcon,
  XIcon
} from '@/components/ui/icons'
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger } from '@/components/ui/context-menu'
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { fileGlyph, fileSuffix } from '@/components/files-panel/file-glyph'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { WindowControlsRoom } from '@/components/app-shell/window-controls'
import { changedFilesSummary, newTabTitle } from './panel-tool-wording'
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
  /** The current tab's content. */
  children: ReactNode
}

/** Content-sized tabs scroll under fixed controls. The picker also exposes
 * full paths when names repeat or the panel is narrow. */
export function PanelTabs({
  tabs,
  currentId,
  onSelect,
  onCloseTab,
  onMoveTab,
  onNewTab,
  onClosePanel,
  actions,
  children
}: PanelTabsProps) {
  const strip = useRef<HTMLElement>(null)
  const dragging = useRef<string | null>(null)
  const choose = useRef<string | null>(null)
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
    const wheel = (event: WheelEvent) => {
      if (event.ctrlKey || event.shiftKey || event.deltaX || !event.deltaY || nav.scrollWidth <= nav.clientWidth) return
      const before = nav.scrollLeft
      nav.scrollLeft += event.deltaY
      if (nav.scrollLeft !== before) event.preventDefault()
    }
    measure()
    nav.addEventListener('wheel', wheel, { passive: false })
    nav.addEventListener('scroll', measure, { passive: true })
    const observer = new ResizeObserver(() => {
      // Reserve room for the picker before revealing the selected tab.
      // Scrolling the strip by hand must not snap back to the selection.
      const selected = nav.querySelector<HTMLElement>('[data-slot="panel-tab"][data-current]')
      selected?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
      measure()
    })
    observer.observe(nav)
    return () => {
      nav.removeEventListener('wheel', wheel)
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
      <header data-tauri-drag-region className="flex h-bar shrink-0 select-none items-center gap-1 pr-1.5 pl-1">
        <nav
          ref={strip}
          aria-label="Side panel tabs"
          onKeyDown={(event) => {
            if (event.altKey || event.shiftKey || event.metaKey || event.ctrlKey) return
            const id = (event.target as HTMLElement).dataset.panelTab
            const i = tabs.findIndex((tab) => tab.id === id)
            if (i < 0) return
            const next =
              event.key === 'Home'
                ? 0
                : event.key === 'End'
                  ? tabs.length - 1
                  : event.key === 'ArrowLeft'
                    ? (i + tabs.length - 1) % tabs.length
                    : event.key === 'ArrowRight'
                      ? (i + 1) % tabs.length
                      : undefined
            if (next !== undefined) {
              event.preventDefault()
              event.stopPropagation()
              focusTab(tabs[next]!.id)
            } else if (event.key === 'Delete' && tabs[i]!.kind !== 'side-chat') {
              event.preventDefault()
              onCloseTab(tabs[i]!.id)
              focusTab()
            }
          }}
          className={cn(
            'flex min-w-0 scroll-px-6 items-center gap-0.5 self-stretch overflow-x-auto',
            hidden.start && 'mask-l-from-90%',
            hidden.end && 'mask-r-from-90%'
          )}
        >
          {tabs.map((tab, index) => (
            <PanelTab
              key={tab.id}
              tab={tab}
              current={tab.id === currentId}
              duplicate={tab.kind === 'file' && tabs.some((other) => other.id !== tab.id && other.title === tab.title)}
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
                        transfer.setData('application/x-bytebite-code-panel-tab', tab.id)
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
        {(hidden.start || hidden.end) && (
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <IconButton size="sm" label="Show open tabs" className="shrink-0 text-muted-foreground">
                <ChevronDownMdIcon />
              </IconButton>
            </DropdownMenuTrigger>
            <DropdownMenuContent
              align="end"
              className="max-w-80"
              onCloseAutoFocus={(event) => {
                if (choose.current) {
                  event.preventDefault()
                  focusTab(choose.current)
                  choose.current = null
                }
              }}
            >
              {tabs.map((tab) => (
                <DropdownMenuItem
                  key={tab.id}
                  onSelect={() => {
                    choose.current = tab.id
                    onSelect(tab.id)
                  }}
                >
                  <CheckLgIcon className={cn('size-3.5 shrink-0', tab.id !== currentId && 'invisible')} />
                  <span className="min-w-0 break-all">{tab.kind === 'file' ? tab.path : tab.title}</span>
                </DropdownMenuItem>
              ))}
            </DropdownMenuContent>
          </DropdownMenu>
        )}
        <div data-tauri-drag-region className="min-w-2 flex-1 self-stretch" />
        {actions}
        <IconButton size="sm" label="Close side panel" onClick={onClosePanel} className="text-muted-foreground">
          <XIcon />
        </IconButton>
        <WindowControlsRoom />
      </header>
      {children}
    </div>
  )
}

const toolIcons = {
  files: FoldersIcon,
  changes: CompareIcon,
  subagent: RobotIcon,
  'side-chat': ChatsIcon,
  new: undefined
}

function PanelTab({
  tab,
  current,
  duplicate,
  onSelect,
  onClose,
  left,
  right,
  onMove,
  drag
}: {
  tab: PanelTabView
  current: boolean
  duplicate: boolean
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
  const suffix = tab.kind === 'file' ? fileSuffix(tab.title) : undefined
  const Glyph = tab.kind === 'file' ? fileGlyph(tab.title) : toolIcons[tab.kind]
  const parent = duplicate && tab.kind === 'file' ? tab.path.split(/[\\/]/).at(-2) : undefined
  const count = tab.kind === 'changes' && tab.files ? tab.files : undefined
  const truncated = tab.kind === 'changes' && tab.truncated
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
            'group/tab relative flex h-control-sm min-w-16 max-w-44 shrink-0 items-center rounded-md transition-control',
            current
              ? 'bg-inset text-foreground'
              : 'text-muted-foreground can-hover:hover:bg-accent can-hover:hover:text-foreground'
          )}
        >
          <RowButton
            variant="quiet"
            data-panel-tab={tab.id}
            tabIndex={current ? 0 : -1}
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
            aria-label={
              tab.kind === 'file'
                ? duplicate
                  ? tab.path
                  : tab.title
                : count
                  ? `${tab.title}, ${changedFilesSummary(count, truncated)}`
                  : undefined
            }
            onClick={onSelect}
            // Room for the close button stays reserved, so tabs do not shift when it shows.
            className="h-full w-auto flex-1 gap-1.5 pr-6 pl-2 text-row"
          >
            {Glyph && <Glyph className="size-3.5 shrink-0 text-muted-foreground" />}
            <span className="flex min-w-0">
              <span className="truncate">{suffix ? tab.title.slice(0, -suffix.length) : tab.title}</span>
              {suffix && <span className="shrink-0">{suffix}</span>}
            </span>
            {parent && <span className="max-w-14 shrink-0 truncate text-xs text-muted-foreground">{parent}</span>}
            {count ? (
              <span aria-hidden="true" className="shrink-0 text-xs text-muted-foreground tabular-nums">
                {count}
                {truncated && '+'}
              </span>
            ) : null}
          </RowButton>
          <IconButton
            size="2xs"
            tabIndex={current ? 0 : -1}
            label={`Close ${duplicate && tab.kind === 'file' ? tab.path : tab.title}`}
            tooltip={tab.kind === 'side-chat' ? 'Discard side chat' : 'Close tab'}
            onClick={(event) => onClose(event.detail === 0)}
            className="absolute right-1 can-hover:opacity-0 can-hover:group-hover/tab:opacity-100 can-hover:group-focus-within/tab:opacity-100 can-hover:group-data-[current=true]/tab:opacity-100"
          >
            <XIcon />
          </IconButton>
        </div>
      </ContextMenuTrigger>
      <ContextMenuContent data-panel-tab-menu>
        <ContextMenuItem onSelect={() => onClose(true)}>
          {tab.kind === 'side-chat' ? 'Discard side chat' : 'Close'}
        </ContextMenuItem>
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
