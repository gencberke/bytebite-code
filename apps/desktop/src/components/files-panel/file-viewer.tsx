import { ChevronLeft, CircleAlert, SquareArrowOutUpRight, TextWrap } from 'lucide-react'
import type { CSSProperties, ReactNode } from 'react'
import { ChatMarkdownDocument } from '@/components/session-timeline/chat-markdown'
import { CopyButton } from '@/components/session-timeline/copy-button'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { Spinner } from '@/components/ui/spinner'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { cn } from '@/lib/class-names'
import type { FileLineView, FileViewerView } from './files-view'

type FileViewerProps = {
  view: FileViewerView
  /** Drill-in: back to the tree, which kept its state. Absent beside the tree. */
  onBack?: () => void
  onWrapChange?: (wrap: boolean) => void
  onModeChange?: (mode: 'source' | 'preview') => void
  onOpenInEditor?: () => void
  onRetry?: () => void
  /** The narrowest widths: "Open in VS Code" drops to its icon and keeps its name as tooltip. */
  compact?: boolean
}

const thousands = (value: number) => value.toLocaleString('en-US')

/**
 * Pending design (GEN-250): one file, read-only, in the Files tab. A file link in chat opens
 * it here at its line, highlighted, with one action to open it in the editor from Settings.
 * The real body is Pierre Diffs' code view, as in Changes; this fixture draws its lines.
 */
export function FileViewer({
  view,
  onBack,
  onWrapChange,
  onModeChange,
  onOpenInEditor,
  onRetry,
  compact = false
}: FileViewerProps) {
  const { state } = view
  const slash = view.path.lastIndexOf('/')
  const folders = slash < 0 ? '' : view.path.slice(0, slash + 1)
  const name = view.path.slice(slash + 1)
  const openLabel = `Open in ${view.editor}`
  const canOpen = state.kind !== 'deleted' && state.kind !== 'loading' && !!onOpenInEditor
  const showsText = state.kind === 'text' || (state.kind === 'markdown' && state.mode === 'source')

  return (
    <div data-slot="file-viewer" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div
        className={cn(
          'flex h-control-md shrink-0 items-center gap-1 border-b border-border pr-1.5',
          onBack ? 'pl-1.5' : 'pl-3'
        )}
      >
        {onBack ? (
          <IconButton size="xs" label="Back to files" onClick={onBack} className="text-muted-foreground">
            <ChevronLeft />
          </IconButton>
        ) : null}
        <p title={view.path} aria-label={`File ${view.path}`} className="flex min-w-0 flex-1 items-baseline text-xs">
          <span className="min-w-0 truncate text-muted-foreground">{folders}</span>
          <span className="max-w-full shrink-0 truncate text-foreground">{name}</span>
        </p>
        {state.kind === 'markdown' && onModeChange ? (
          <ToggleGroup
            type="single"
            size="sm"
            aria-label="Show Markdown as"
            value={state.mode}
            onValueChange={(mode) => (mode ? onModeChange(mode as 'source' | 'preview') : undefined)}
          >
            <ToggleGroupItem value="source">Source</ToggleGroupItem>
            <ToggleGroupItem value="preview">Preview</ToggleGroupItem>
          </ToggleGroup>
        ) : null}
        {showsText && onWrapChange ? (
          <IconButton
            size="xs"
            label={view.wrap ? 'Do not wrap lines' : 'Wrap lines'}
            aria-pressed={view.wrap}
            onClick={() => onWrapChange(!view.wrap)}
            className="text-muted-foreground"
          >
            <TextWrap />
          </IconButton>
        ) : null}
        <CopyButton text={view.path} label="Copy path" className="text-muted-foreground" />
        {canOpen ? (
          compact ? (
            <IconButton size="xs" label={openLabel} onClick={onOpenInEditor} className="text-muted-foreground">
              <SquareArrowOutUpRight />
            </IconButton>
          ) : (
            <Button variant="ghost" size="xs" onClick={onOpenInEditor} className="shrink-0 text-muted-foreground">
              <SquareArrowOutUpRight />
              {openLabel}
            </Button>
          )
        ) : null}
      </div>

      {state.kind === 'text' && state.plain ? (
        // The header's "Open in" is the way to the whole file; the note does not repeat it.
        <p role="status" className="shrink-0 px-3 py-2 text-xs text-muted-foreground">
          Showing lines {thousands(state.plain.from)}–{thousands(state.plain.to)} of a large file as plain text.
        </p>
      ) : null}

      <div className="min-h-0 flex-1 overflow-auto bg-editor-surface text-foreground">
        {state.kind === 'text' ? (
          <CodeLines lines={state.lines} wrap={view.wrap} highlight={state.highlight} plain={!!state.plain} />
        ) : state.kind === 'markdown' ? (
          state.mode === 'source' ? (
            <CodeLines lines={state.source} wrap={view.wrap} />
          ) : (
            <ChatMarkdownDocument text={state.text} className="px-4 py-3 text-chat-foreground" />
          )
        ) : state.kind === 'image' ? (
          <figure className="flex flex-col items-center gap-2 p-4">
            <img src={state.url} alt={name} className="max-h-96 max-w-full rounded-md object-contain" />
            <figcaption className="text-xs text-muted-foreground tabular-nums">{state.detail}</figcaption>
          </figure>
        ) : state.kind === 'loading' ? (
          <ViewerMessage>
            <Spinner />
            Loading file
          </ViewerMessage>
        ) : state.kind === 'deleted' ? (
          <ViewerMessage>This file was deleted from the workspace.</ViewerMessage>
        ) : state.kind === 'binary' ? (
          <ViewerMessage action={canOpen ? <OpenButton label={openLabel} onClick={onOpenInEditor} /> : null}>
            Binary file, {state.detail}. It cannot be shown here.
          </ViewerMessage>
        ) : state.kind === 'outside' ? (
          <ViewerMessage action={canOpen ? <OpenButton label={openLabel} onClick={onOpenInEditor} /> : null}>
            This file is outside the session's workspace, so it is not shown here.
          </ViewerMessage>
        ) : (
          <ViewerMessage
            action={
              onRetry ? (
                <Button variant="ghost" size="sm" onClick={onRetry}>
                  Retry
                </Button>
              ) : null
            }
          >
            <CircleAlert className="size-4 shrink-0 text-destructive" />
            {state.message}
          </ViewerMessage>
        )}
      </div>
    </div>
  )
}

/** Lines with their numbers, as a diff body draws them; the linked lines carry the current wash. */
function CodeLines({
  lines,
  wrap,
  highlight,
  plain = false
}: {
  lines: FileLineView[]
  wrap: boolean
  highlight?: { from: number; to: number }
  plain?: boolean
}) {
  const widest = Math.max(1, ...lines.map((line) => String(line.number).length))
  const gutter = { '--code-gutter-width': `${widest + 2}ch` } as CSSProperties
  return (
    <div data-slot="file-lines" style={gutter} className="py-1 font-mono text-chat-code text-chat-code-foreground">
      {lines.map((line) => {
        const marked = !!highlight && line.number >= highlight.from && line.number <= highlight.to
        return (
          <div
            key={line.number}
            data-highlighted={marked || undefined}
            aria-current={marked && line.number === highlight?.from ? 'location' : undefined}
            className={cn('flex', !wrap && 'w-max min-w-full', marked && 'bg-accent')}
          >
            <span
              className={cn(
                'w-(--code-gutter-width) shrink-0 pr-2 text-right tabular-nums select-none',
                marked ? 'text-chat-foreground' : 'text-chat-foreground-faint'
              )}
            >
              {line.number}
            </span>
            <span
              className={cn(
                'pr-3 pl-2',
                wrap ? 'min-w-0 flex-1 break-all whitespace-pre-wrap' : 'flex-1 whitespace-pre',
                // Plain text past the highlighting limit; otherwise comments step back, as a theme would.
                !plain && line.comment && 'text-chat-foreground-faint'
              )}
            >
              {line.text || ' '}
            </span>
          </div>
        )
      })}
    </div>
  )
}

function OpenButton({ label, onClick }: { label: string; onClick?: () => void }) {
  return (
    <Button variant="outline" size="sm" onClick={onClick}>
      <SquareArrowOutUpRight />
      {label}
    </Button>
  )
}

function ViewerMessage({ children, action }: { children: ReactNode; action?: ReactNode }) {
  return (
    <div className="flex h-full min-h-40 flex-col items-center justify-center gap-3 px-6 text-center text-row text-muted-foreground">
      <p className="flex items-center gap-2">{children}</p>
      {action}
    </div>
  )
}
