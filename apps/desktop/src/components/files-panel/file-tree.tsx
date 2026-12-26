import {
  ChevronRightMdIcon,
  DotsHorizontalIcon,
  ExclamationMarkCircleIcon,
  FileDocumentIcon,
  ImageSquareIcon,
  PlaySmIcon,
  GridIcon,
  ArchiveIcon,
  CodeSquareSlashIcon,
  SoundOnIcon
} from '@/components/ui/icons'
import {
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
  type ReactNode
} from 'react'
import { Button } from '@/components/ui/button'
import { PendingIcon } from '@/components/ui/pending-icon'
import { cn } from '@/lib/class-names'
import type { FileChangeMark, FileTreeRowView, FileTreeState } from './files-view'
import { folderReadFailed, loadingFiles, retry, unavailable } from './files-wording'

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
  initialScrollTop?: number
  onScrollTop?: (top: number) => void
  onRetryFolder?: (row: FileTreeRowView) => void
}

/** Files use the Changes list row shape with a roving keyboard focus and bounded DOM. */
export function FileTree({
  state,
  onToggle,
  onOpen,
  onRetry,
  onRetryFolder,
  initialScrollTop,
  onScrollTop
}: FileTreeProps) {
  if (state.kind === 'loading') {
    return (
      <TreeMessage>
        <PendingIcon />
        {loadingFiles}
      </TreeMessage>
    )
  }
  if (state.kind === 'empty') return <TreeMessage>This workspace has no files yet.</TreeMessage>
  if (state.kind === 'error') {
    return (
      <TreeMessage>
        <ExclamationMarkCircleIcon className="size-4 text-destructive" />
        <span>{state.message}</span>
        {onRetry && state.retry ? (
          <Button variant="ghost" size="sm" onClick={onRetry}>
            {retry}
          </Button>
        ) : null}
      </TreeMessage>
    )
  }
  return (
    <TreeRows
      rows={state.rows}
      onToggle={onToggle}
      onOpen={onOpen}
      onRetryFolder={onRetryFolder}
      initialScrollTop={initialScrollTop}
      onScrollTop={onScrollTop}
    />
  )
}

function TreeRows({
  rows,
  onToggle,
  onOpen,
  onRetryFolder,
  initialScrollTop = 0,
  onScrollTop
}: {
  initialScrollTop?: number
  onScrollTop?: (top: number) => void
  rows: FileTreeRowView[]
  onToggle?: (row: FileTreeRowView) => void
  onOpen?: (row: FileTreeRowView) => void
  onRetryFolder?: (row: FileTreeRowView) => void
}) {
  const tree = useRef<HTMLDivElement>(null)
  const [focused, setFocused] = useState(() => rows.find((row) => row.selected)?.id ?? rows[0]?.id)
  const [viewport, setViewport] = useState({ top: initialScrollTop, height: 0, rowHeight: 32 })
  const focusRequest = useRef<string>(undefined)
  const ownsFocus = useRef(false)
  const lastIndex = useRef(0)
  const typed = useRef({ text: '', time: 0 })
  useLayoutEffect(() => {
    const node = tree.current
    if (!node) return
    node.scrollTop = initialScrollTop
    const measure = () => {
      const rowHeight = node.querySelector('[role="treeitem"]')?.getBoundingClientRect().height || 32
      setViewport({ top: node.scrollTop, height: node.clientHeight, rowHeight })
    }
    measure()
    if (typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(measure)
    observer.observe(node)
    return () => observer.disconnect()
    // The remembered offset is used only on mount.
  }, [])
  const focusedIndex = rows.findIndex((row) => row.id === focused)
  const fallback =
    rows.findLast((row) => focused?.startsWith(row.id + '/')) ?? rows[Math.min(lastIndex.current, rows.length - 1)]
  const currentId = focusedIndex < 0 ? fallback?.id : focused
  const focus = (id: string | undefined) => {
    if (!id) return
    const node = [...(tree.current?.querySelectorAll<HTMLElement>('[data-row-id]') ?? [])].find(
      (row) => row.dataset.rowId === id
    )
    if (node) {
      node.focus()
      node.scrollIntoView?.({ block: 'nearest' })
    } else {
      focusRequest.current = id
      setFocused(id)
    }
  }
  useLayoutEffect(() => {
    const active = document.activeElement
    if (active !== document.body && !tree.current?.contains(active)) {
      ownsFocus.current = false
      focusRequest.current = undefined
    }
    if (focusedIndex < 0 && currentId) {
      if (ownsFocus.current) focus(currentId)
      else setFocused(currentId)
    } else if (focusedIndex >= 0) {
      lastIndex.current = focusedIndex
    }
    if (focusRequest.current === currentId) {
      focusRequest.current = undefined
      focus(currentId)
    }
  })
  const activate = (row: FileTreeRowView) => {
    if (row.unavailable || row.action?.kind === 'loading' || (row.action?.kind === 'error' && !row.retry)) return
    if (row.kind === 'folder') onToggle?.(row)
    else onOpen?.(row)
  }
  const onKeyDown = (event: KeyboardEvent) => {
    // A control inside the tree, such as Retry, keeps its own keys.
    if ((event.target as HTMLElement).getAttribute('role') !== 'treeitem') return
    const index = focusedIndex
    const row = rows[index]
    if (!row) return
    const parent = rows.slice(0, index).findLast((candidate) => candidate.depth === row.depth - 1)
    const move: Record<string, () => void> = {
      ArrowDown: () => focus(rows[index + 1]?.id),
      ArrowUp: () => focus(rows[index - 1]?.id),
      Home: () => focus(rows[0]?.id),
      End: () => focus(rows.at(-1)?.id),
      ArrowRight: () =>
        row.kind === 'folder'
          ? row.expanded
            ? focus(rows[index + 1]?.depth === row.depth + 1 ? rows[index + 1]?.id : undefined)
            : onToggle?.(row)
          : undefined,
      ArrowLeft: () => (row.kind === 'folder' && row.expanded ? onToggle?.(row) : focus(parent?.id)),
      Enter: () => activate(row),
      ' ': () => activate(row)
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
      const time = Date.now()
      const text = time - typed.current.time < 600 && typed.current.text !== key ? typed.current.text + key : key
      typed.current = { text, time }
      const after = [...rows.slice(index + 1), ...rows.slice(0, index + 1)]
      focus(after.find((candidate) => candidate.name.toLowerCase().startsWith(text))?.id)
    }
  }

  const { top, height, rowHeight } = viewport
  const windowed = rows.length > 80
  const layout = useMemo(() => {
    let height = 0
    const positions = rows.map((row) => {
      const start = height
      height += row.children === 'error' ? rowHeight * 2 : rowHeight
      return { row, start, end: height }
    })
    return { positions, height }
  }, [rows, rowHeight])
  const previousLayout = useRef(layout)
  useLayoutEffect(() => {
    const previous = previousLayout.current
    if (previous === layout) return
    previousLayout.current = layout
    const node = tree.current
    if (!node) return
    const anchor = previous.positions.find(({ end }) => end > top)
    const replacement = layout.positions.find(({ row }) => row.id === anchor?.row.id)
    if (anchor && replacement && anchor.start !== replacement.start) {
      node.scrollTop = replacement.start + top - anchor.start
      setViewport((current) => ({ ...current, top: node.scrollTop }))
    }
  }, [layout, top])
  const visibleRows = layout.positions.filter(
    ({ row, start, end }) =>
      !windowed || row.id === currentId || (end >= top - rowHeight * 8 && start <= top + height + rowHeight * 8)
  )
  return (
    <div
      ref={tree}
      role="tree"
      aria-label="Project files"
      onKeyDown={onKeyDown}
      onFocus={() => {
        ownsFocus.current = true
      }}
      onBlur={(event) => {
        if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) ownsFocus.current = false
      }}
      onScroll={(event) => {
        const top = event.currentTarget.scrollTop
        setViewport((current) => ({ ...current, top }))
        onScrollTop?.(top)
      }}
      style={{ overflowAnchor: 'none' }}
      className="flex min-h-0 flex-1 flex-col overflow-y-auto bg-editor-surface text-foreground"
    >
      <div
        className={windowed ? 'relative shrink-0' : undefined}
        style={windowed ? { height: layout.height } : undefined}
      >
        {visibleRows.map(({ row, start }) => (
          <div
            key={row.id}
            className={windowed ? 'absolute inset-x-0' : undefined}
            role="none"
            style={windowed ? { top: start } : undefined}
          >
            <TreeRow
              row={row}
              focusable={row.id === currentId}
              onFocus={() => setFocused(row.id)}
              onActivate={() => activate(row)}
              onRetry={
                row.action
                  ? () => {
                      // Focus stays in the tree when the row gives way to the read it starts.
                      focus(row.id)
                      activate(row)
                    }
                  : onRetryFolder
                    ? () => {
                        focus(row.id)
                        onRetryFolder(row)
                      }
                    : undefined
              }
            />
          </div>
        ))}
      </div>
    </div>
  )
}

function fileGlyph(name: string) {
  const extension = name.split('.').at(-1)?.toLowerCase() ?? ''
  if (/^(png|jpe?g|gif|webp|svg|apng)$/.test(extension)) return ImageSquareIcon
  if (/^(mp4|mov|m4v|webm|ogv)$/.test(extension)) return PlaySmIcon
  if (/^(wav|mp3|m4a|ogg|opus|flac|aac)$/.test(extension)) return SoundOnIcon
  if (/^(xlsx|csv|tsv)$/.test(extension)) return GridIcon
  if (/^(zip|jar|epub)$/.test(extension)) return ArchiveIcon
  if (/^(js|jsx|ts|tsx|py|rs|go|json|css|html|java|cpp|sh)$/.test(extension)) return CodeSquareSlashIcon
  return FileDocumentIcon
}

/** Keep room for long names even when the folder tree is several levels deep. */
const indent = (depth: number, extra = 0) =>
  ({ paddingInlineStart: `calc(var(--spacing) * ${3 + Math.min(depth + extra, 8) * 2})` }) as CSSProperties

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
  const Glyph = fileGlyph(row.name)
  const suffix = !folder && !row.action && row.name.match(/^.+(\.[a-z0-9]{1,10})$/i)?.[1]
  const mark = row.change && row.change !== true ? marks[row.change] : undefined
  const errorId = useId()
  const action = row.action?.kind
  const item = (
    <div
      role="treeitem"
      data-row-id={row.id}
      data-current={row.selected ? 'true' : undefined}
      data-action={action}
      aria-level={row.depth + 1}
      aria-setsize={row.siblings}
      aria-posinset={row.position}
      aria-disabled={!!row.unavailable || action === 'loading' || (action === 'error' && !row.retry) || undefined}
      aria-expanded={folder ? !!row.expanded : undefined}
      aria-selected={row.selected ? true : undefined}
      aria-busy={row.children === 'loading' || action === 'loading' || undefined}
      aria-describedby={row.children === 'error' ? errorId : undefined}
      tabIndex={focusable ? 0 : -1}
      aria-label={
        suffix
          ? row.name +
            (mark ? ', ' + mark.label : '') +
            (row.unavailable ? ', ' + row.unavailable : '') +
            (row.ignored ? ', ignored' : '')
          : undefined
      }
      title={row.name}
      onFocus={onFocus}
      // A failed read's message is not a control; Enter on it or its Retry reads again.
      onClick={action === 'error' ? undefined : onActivate}
      style={indent(row.depth)}
      // Keep Git decorations in a fixed trailing column.
      className={cn(
        'relative flex h-control-sm cursor-default items-center gap-1.5 text-xs transition-control select-none focus-ring-inset',
        folder && 'font-medium',
        action === 'error'
          ? 'min-w-0'
          : 'shrink-0 pr-3 hover:bg-accent active:bg-accent-pressed data-[current=true]:bg-accent'
      )}
    >
      {row.depth > 0 && <span aria-hidden className="absolute inset-y-0 -ml-1 w-px bg-border" />}
      <span aria-hidden="true" className="flex size-3.5 shrink-0 items-center justify-center text-muted-foreground">
        {row.children === 'loading' || action === 'loading' ? (
          <PendingIcon className="size-3.5" />
        ) : action === 'more' ? (
          <DotsHorizontalIcon className="size-3.5" />
        ) : folder ? (
          <ChevronRightMdIcon
            className={cn('size-3.5 transition-transform motion-reduce:transition-none', row.expanded && 'rotate-90')}
          />
        ) : !action ? (
          <Glyph className="size-3.5" />
        ) : null}
      </span>
      <span
        className={cn(
          'flex min-w-0',
          action !== 'error' && 'flex-1',
          action || row.ignored || row.unavailable ? 'text-muted-foreground' : 'text-foreground',
          row.change === 'deleted' && 'line-through'
        )}
      >
        <span className="truncate">{suffix ? row.name.slice(0, -suffix.length) : row.name}</span>
        {suffix && <span className="shrink-0">{suffix}</span>}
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
      {row.unavailable ? (
        // Says on the row why it does not open; the tooltip names what it is.
        <span title={row.unavailable} className="shrink-0 text-muted-foreground">
          <span aria-hidden="true">{unavailable}</span>
          <span className="sr-only">, {row.unavailable}</span>
        </span>
      ) : null}
      {row.ignored ? <span className="sr-only">, ignored</span> : null}
    </div>
  )
  if (action === 'error') {
    // A failed read of the folder's listing: the folder error row, its message the row itself.
    return (
      <div role="none" className="flex h-control-sm shrink-0 items-center gap-2 pr-3">
        {item}
        {row.retry && onRetry ? <RetryButton onRetry={onRetry} /> : null}
      </div>
    )
  }
  return (
    <>
      {item}
      {row.children === 'error' ? (
        <div
          role="none"
          style={indent(row.depth, 1)}
          className="flex h-control-sm shrink-0 items-center gap-2 pr-3 text-xs"
        >
          <span aria-hidden="true" className="size-3.5 shrink-0" />
          <span id={errorId} className="min-w-0 truncate text-muted-foreground">
            {row.errorMessage ?? folderReadFailed}
          </span>
          {row.retry !== false && onRetry ? <RetryButton onRetry={onRetry} /> : null}
        </div>
      ) : null}
    </>
  )
}

function RetryButton({ onRetry }: { onRetry: () => void }) {
  return (
    <Button variant="ghost" size="2xs" onClick={onRetry}>
      {retry}
    </Button>
  )
}

function TreeMessage({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-full min-h-40 flex-1 bg-editor-surface items-center justify-center gap-2 px-6 text-center text-row text-muted-foreground">
      {children}
    </div>
  )
}
