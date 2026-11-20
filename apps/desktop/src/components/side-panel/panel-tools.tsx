import { FolderTree, GitCompareArrows, Globe, X, type LucideIcon } from 'lucide-react'
import { useEffect, useRef, type KeyboardEvent as ReactKeyboardEvent } from 'react'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { IconButton } from '@/components/ui/icon-button'
import { Kbd } from '@/components/ui/kbd'
import { RowButton } from '@/components/ui/row-button'
import type { PanelToolId, PanelToolView } from './side-panel-view'

const icons: Record<PanelToolId, LucideIcon> = { changes: GitCompareArrows, browser: Globe, files: FolderTree }
/** T3 Code's launcher keys: one letter opens a tool while the list shows. */
const keys: Record<PanelToolId, string> = { changes: 'D', browser: 'B', files: 'F' }

type PanelToolsProps = {
  tools: PanelToolView[]
  onOpen: (tool: PanelToolId) => void
  onClose: () => void
}

/**
 * The side panel before it shows a tool, after T3 Code's, Codex's and Capy's: what it can show
 * beside this Session. Choosing one shows it; the tool's back button returns here. As in T3
 * Code, a tool's letter opens it while focus is not in a text field, and the arrow keys move
 * between the tools.
 */
export function PanelTools({ tools, onOpen, onClose }: PanelToolsProps) {
  const list = useRef<HTMLUListElement>(null)
  const latest = useRef({ tools, onOpen })
  latest.current = { tools, onOpen }
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || event.metaKey || event.ctrlKey || event.altKey) return
      if (typingTarget(event.target) || document.querySelector('[role="dialog"], [role="menu"]')) return
      const tool = latest.current.tools.find((entry) => !entry.planned && keys[entry.id] === event.key.toUpperCase())
      if (!tool) return
      event.preventDefault()
      latest.current.onOpen(tool.id)
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [])
  const moveFocus = (event: ReactKeyboardEvent) => {
    const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0
    const rows = [...(list.current?.querySelectorAll('button') ?? [])]
    if (!step || !rows.length) return
    event.preventDefault()
    const index = rows.indexOf(document.activeElement as HTMLButtonElement)
    rows[(index + step + rows.length) % rows.length]?.focus()
  }
  return (
    <div data-slot="panel-tools" className="flex min-h-0 flex-1 flex-col">
      <header data-tauri-drag-region className="flex h-bar shrink-0 items-center gap-1 pr-1.5 pl-3">
        <span className="text-label text-sidebar-secondary-foreground">Side panel</span>
        <div data-tauri-drag-region className="flex-1 self-stretch" />
        <IconButton size="sm" label="Close side panel" onClick={onClose} className="text-sidebar-secondary-foreground">
          <X />
        </IconButton>
      </header>
      <ul ref={list} aria-label="Side panel tools" onKeyDown={moveFocus} className="flex flex-col gap-1 px-2 pt-1 pb-3">
        {tools.map((tool) => {
          const Icon = icons[tool.id]
          const body = (
            <>
              <span className="flex size-8 shrink-0 items-center justify-center rounded-md bg-muted text-foreground">
                <Icon className="size-4" />
              </span>
              <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                <span className="text-row text-foreground">{tool.title}</span>
                <span className="truncate text-xs text-muted-foreground">{tool.description}</span>
              </span>
              {tool.planned ? (
                <span className="shrink-0 text-xs text-muted-foreground">Planned</span>
              ) : (
                <span className="flex shrink-0 items-center gap-2 text-xs text-muted-foreground tabular-nums">
                  {tool.summary}
                  {tool.counts ? <ChangeCounts {...tool.counts} /> : null}
                  <Kbd aria-hidden="true">{keys[tool.id]}</Kbd>
                </span>
              )}
            </>
          )
          return (
            <li key={tool.id}>
              {tool.planned ? (
                <div className="flex items-center gap-3 p-2">{body}</div>
              ) : (
                <RowButton onClick={() => onOpen(tool.id)} className="gap-3 p-2">
                  {body}
                </RowButton>
              )}
            </li>
          )
        })}
      </ul>
    </div>
  )
}

const typingTarget = (target: EventTarget | null) =>
  target instanceof HTMLElement && (target.isContentEditable || !!target.closest('input, textarea, select'))
