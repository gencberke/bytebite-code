import { Plus, X } from 'lucide-react'
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import type { PanelTabView } from './panel-tabs-view'

type PanelTabsProps = {
  tabs: PanelTabView[]
  currentId: string
  onSelect: (id: string) => void
  onCloseTab: (id: string) => void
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
 * Pending design (GEN-250, D-62): the side panel's one header bar. Tabs of what is open (Changes,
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
  onNewTab,
  onClosePanel,
  actions,
  currentStyle = 'text',
  children
}: PanelTabsProps) {
  const strip = useRef<HTMLElement>(null)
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
    <div data-slot="panel-tabs" className="flex min-h-0 flex-1 flex-col">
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
          {tabs.map((tab) => (
            <PanelTab
              key={tab.id}
              tab={tab}
              current={tab.id === currentId}
              style={currentStyle}
              onSelect={() => onSelect(tab.id)}
              onClose={() => onCloseTab(tab.id)}
            />
          ))}
        </nav>
        {/* After the last tab, and still in reach when the strip scrolls. */}
        <IconButton size="sm" label="New tab" onClick={onNewTab} className="shrink-0 text-muted-foreground">
          <Plus />
        </IconButton>
        <div data-tauri-drag-region className="min-w-2 flex-1 self-stretch" />
        {actions}
        <IconButton size="sm" label="Close side panel" onClick={onClosePanel} className="text-muted-foreground">
          <X />
        </IconButton>
      </header>
      {children}
    </div>
  )
}

function PanelTab({
  tab,
  current,
  style,
  onSelect,
  onClose
}: {
  tab: PanelTabView
  current: boolean
  style: 'text' | 'fill'
  onSelect: () => void
  onClose: () => void
}) {
  const count = tab.kind === 'changes' && tab.files ? tab.files : undefined
  const element = useRef<HTMLDivElement>(null)
  // The current tab stays in view when the strip scrolls.
  useEffect(() => {
    if (current) element.current?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }, [current])
  return (
    <div
      ref={element}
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
        onClick={onClose}
        className="absolute right-1 can-hover:opacity-0 can-hover:group-hover/tab:opacity-100 can-hover:group-focus-within/tab:opacity-100 can-hover:group-data-[current=true]/tab:opacity-100"
      >
        <X />
      </IconButton>
    </div>
  )
}
