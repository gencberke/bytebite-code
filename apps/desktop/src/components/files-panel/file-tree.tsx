import { ChevronRight, CircleAlert } from 'lucide-react'
import { useRef, useState, type CSSProperties, type KeyboardEvent, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { Spinner } from '@/components/ui/spinner'
import { cn } from '@/lib/class-names'
import type { FileChangeMark, FileTreeRowView, FileTreeState } from './files-view'

/** The letters and colors of the Changes tab, so a file reads the same in both. */
const marks: Record<FileChangeMark, { letter: string; label: string; tone: string }> = {
  modified: { letter: 'M', label: 'Modified', tone: 'text-git-decoration-modified' },
  added: { letter: 'A', label: 'Added', tone: 'text-git-decoration-added' },
  // No untracked color is exposed as a utility yet; untracked reads as added (GEN-250 report).
  untracked: { letter: 'U', label: 'Untracked', tone: 'text-git-decoration-added' },
  deleted: { letter: 'D', label: 'Deleted', tone: 'text-git-decoration-deleted' }
}

type FileTreeProps = {
  state: FileTreeState
  onToggle?: (row: FileTreeRowView) => void
  onOpen?: (row: FileTreeRowView) => void
  onRetry?: () => void
  onRetryFolder?: (row: FileTreeRowView) => void
}

/**
 * Pending design (GEN-250): the Project's files, drawn as a sibling of the Changes list: its row
 * height, type step, face and states, a folder as a chevron and a name, a file's name aligned
 * with them, and Changes' letters at the end. It renders flat
 * rows with a depth, the shape a headless tree hands over, so the same row can later be
 * drawn by a windowed tree with its keyboard model: one tab stop, ↑ ↓ to move, → to open a
 * folder or enter it, ← to close it or go to its folder, Home and End, Enter to open a file,
 * and type-ahead on names.
 */
export function FileTree({ state, onToggle, onOpen, onRetry, onRetryFolder }: FileTreeProps) {
  if (state.kind === 'loading') {
    return (
      <TreeMessage>
        <Spinner />
        Loading files
      </TreeMessage>
    )
  }
  if (state.kind === 'empty') return <TreeMessage>This workspace has no files yet.</TreeMessage>
  if (state.kind === 'error') {
    return (
      <TreeMessage>
        <CircleAlert className="size-4 text-destructive" />
        <span>{state.message}</span>
        {onRetry ? (
          <Button variant="ghost" size="sm" onClick={onRetry}>
            Retry
          </Button>
        ) : null}
      </TreeMessage>
    )
  }
  return <TreeRows rows={state.rows} onToggle={onToggle} onOpen={onOpen} onRetryFolder={onRetryFolder} />
}

function TreeRows({
  rows,
  onToggle,
  onOpen,
  onRetryFolder
}: {
  rows: FileTreeRowView[]
  onToggle?: (row: FileTreeRowView) => void
  onOpen?: (row: FileTreeRowView) => void
  onRetryFolder?: (row: FileTreeRowView) => void
}) {
  const tree = useRef<HTMLDivElement>(null)
  const [focused, setFocused] = useState(() => rows.find((row) => row.selected)?.id ?? rows[0]?.id)
  const focus = (id: string | undefined) => {
    if (!id) return
    setFocused(id)
    tree.current?.querySelector<HTMLElement>(`[data-row-id="${CSS.escape(id)}"]`)?.focus()
  }
  const onKeyDown = (event: KeyboardEvent) => {
    // A control inside the tree, such as Retry, keeps its own keys.
    if ((event.target as HTMLElement).getAttribute('role') !== 'treeitem') return
    const index = rows.findIndex((row) => row.id === focused)
    const row = rows[index]
    if (!row) return
    const parent = rows.slice(0, index).findLast((candidate) => candidate.depth === row.depth - 1)
    const move: Record<string, () => void> = {
      ArrowDown: () => focus(rows[index + 1]?.id),
      ArrowUp: () => focus(rows[index - 1]?.id),
      Home: () => focus(rows[0]?.id),
      End: () => focus(rows.at(-1)?.id),
      ArrowRight: () =>
        row.kind === 'folder' ? (row.expanded ? focus(rows[index + 1]?.id) : onToggle?.(row)) : undefined,
      ArrowLeft: () => (row.kind === 'folder' && row.expanded ? onToggle?.(row) : focus(parent?.id)),
      Enter: () => (row.kind === 'folder' ? onToggle?.(row) : onOpen?.(row)),
      ' ': () => (row.kind === 'folder' ? onToggle?.(row) : onOpen?.(row))
    }
    const action = move[event.key]
    if (action) {
      event.preventDefault()
      action()
      return
    }
    // Type-ahead: the next visible row whose name starts with the typed character.
    if (event.key.length === 1 && !event.metaKey && !event.ctrlKey && !event.altKey) {
      const key = event.key.toLowerCase()
      const after = [...rows.slice(index + 1), ...rows.slice(0, index)]
      focus(after.find((candidate) => candidate.name.toLowerCase().startsWith(key))?.id)
    }
  }

  return (
    <div
      ref={tree}
      role="tree"
      aria-label="Project files"
      onKeyDown={onKeyDown}
      className="flex min-h-0 flex-1 flex-col overflow-y-auto bg-editor-surface text-foreground"
    >
      {rows.map((row) => (
        <TreeRow
          key={row.id}
          row={row}
          focusable={row.id === focused}
          onFocus={() => setFocused(row.id)}
          onActivate={() => (row.kind === 'folder' ? onToggle?.(row) : onOpen?.(row))}
          onRetry={onRetryFolder ? () => onRetryFolder(row) : undefined}
        />
      ))}
    </div>
  )
}

/** Indent: the Changes rows' own 12px, then 12px per level, on the 4px grid. */
const indent = (depth: number, extra = 0) =>
  ({ paddingInlineStart: `calc(var(--spacing) * ${3 + (depth + extra) * 3})` }) as CSSProperties

function TreeRow({
  row,
  focusable,
  onFocus,
  onActivate,
  onRetry
}: {
  row: FileTreeRowView
  focusable: boolean
  onFocus: () => void
  onActivate: () => void
  onRetry?: () => void
}) {
  const folder = row.kind === 'folder'
  const mark = row.change && row.change !== true ? marks[row.change] : undefined
  const errorId = `${row.id}-error`
  return (
    <>
      <div
        role="treeitem"
        data-row-id={row.id}
        data-current={row.selected ? 'true' : undefined}
        aria-level={row.depth + 1}
        aria-setsize={row.siblings}
        aria-posinset={row.position}
        aria-expanded={folder ? !!row.expanded : undefined}
        aria-selected={row.selected ? true : undefined}
        aria-busy={row.children === 'loading' || undefined}
        aria-describedby={row.children === 'error' ? errorId : undefined}
        tabIndex={focusable ? 0 : -1}
        title={row.name}
        onFocus={onFocus}
        onClick={onActivate}
        style={indent(row.depth)}
        // The Changes row's shape: its height, inline padding, gap and text step, washed as a RowButton.
        className="flex h-control-md shrink-0 cursor-default items-center gap-2 pr-3 text-xs transition-control select-none focus-ring-inset hover:bg-accent active:bg-accent-pressed data-[current=true]:bg-accent"
      >
        <span aria-hidden="true" className="flex size-3.5 shrink-0 items-center justify-center text-muted-foreground">
          {row.children === 'loading' ? (
            <Spinner className="size-3.5" />
          ) : folder ? (
            <ChevronRight
              className={cn('size-3.5 transition-transform motion-reduce:transition-none', row.expanded && 'rotate-90')}
            />
          ) : null}
        </span>
        <span
          className={cn(
            'min-w-0 flex-1 truncate',
            row.ignored ? 'text-muted-foreground' : 'text-foreground',
            row.change === 'deleted' && 'line-through'
          )}
        >
          {row.name}
        </span>
        {mark ? (
          <span title={mark.label} className={cn('w-3 shrink-0 text-center font-mono font-medium', mark.tone)}>
            {mark.letter}
            <span className="sr-only">, {mark.label}</span>
          </span>
        ) : row.change === true ? (
          // A folder holding changes: one small neutral dot in the letters' column.
          <span title="Contains changes" className="flex w-3 shrink-0 justify-center">
            <span className="size-1 rounded-full bg-muted-foreground" />
            <span className="sr-only">, contains changes</span>
          </span>
        ) : null}
        {row.ignored ? <span className="sr-only">, ignored</span> : null}
      </div>
      {row.children === 'error' ? (
        <div
          role="none"
          style={indent(row.depth, 1)}
          className="flex h-control-md shrink-0 items-center gap-2 pr-3 text-xs"
        >
          <span aria-hidden="true" className="size-3.5 shrink-0" />
          <span id={errorId} className="min-w-0 truncate text-muted-foreground">
            Could not read this folder.
          </span>
          {onRetry ? (
            <Button variant="ghost" size="2xs" onClick={onRetry}>
              Retry
            </Button>
          ) : null}
        </div>
      ) : null}
    </>
  )
}

function TreeMessage({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-full min-h-40 flex-1 bg-editor-surface items-center justify-center gap-2 px-6 text-center text-row text-muted-foreground">
      {children}
    </div>
  )
}
