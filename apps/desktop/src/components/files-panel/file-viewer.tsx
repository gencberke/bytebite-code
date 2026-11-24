import { CircleAlert, Eye, SquareArrowOutUpRight, TextWrap } from 'lucide-react'
import type { CSSProperties, ReactNode } from 'react'
import { ChatMarkdownDocument } from '@/components/session-timeline/chat-markdown'
import { CopyButton } from '@/components/session-timeline/copy-button'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { Spinner } from '@/components/ui/spinner'
import { cn } from '@/lib/class-names'
import type { FileLineView, FileViewerView } from './files-view'

type FileViewerProps = {
  view: FileViewerView
  onWrapChange?: (wrap: boolean) => void
  onModeChange?: (mode: 'source' | 'preview') => void
  onOpenInEditor?: () => void
  onRetry?: () => void
}

const thousands = (value: number) => value.toLocaleString('en-US')

/**
 * Pending design (GEN-250): one file, read-only, in its own side panel tab; its name is the
 * tab's. Under the panel's header one quiet row, as Changes has its count row: the path, then
 * icon-only actions (wrap, Markdown preview, copy path, open in the editor from Settings). Lines
 * do not wrap until Wrap is on. A file link opens it at its line, washed. The real body is Pierre
 * Diffs' code view, as in Changes; this fixture draws its lines.
 */
export function FileViewer({ view, onWrapChange, onModeChange, onOpenInEditor, onRetry }: FileViewerProps) {
  const { state } = view
  const slash = view.path.lastIndexOf('/')
  const folders = slash < 0 ? '' : view.path.slice(0, slash)
  const name = view.path.slice(slash + 1)
  const canOpen = state.kind !== 'deleted' && state.kind !== 'loading' && !!onOpenInEditor
  const showsText = state.kind === 'text' || (state.kind === 'markdown' && state.mode === 'source')
  const editor = view.editor === 'default app' ? 'the default app' : view.editor

  return (
    <div data-slot="file-viewer" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="flex h-control-md shrink-0 items-center gap-1 border-b border-border pr-1.5 pl-3 text-xs">
        <p title={view.path} className="flex min-w-0 flex-1 items-baseline">
          <span className="min-w-0 truncate text-muted-foreground">{folders}</span>
          <span className="max-w-full shrink-0 truncate text-foreground">
            {folders ? <span className="text-muted-foreground">/</span> : null}
            {name}
          </span>
        </p>
        {showsText && onWrapChange ? (
          <IconButton
            size="xs"
            label="Wrap lines"
            aria-pressed={view.wrap}
            onClick={() => onWrapChange(!view.wrap)}
            className="text-muted-foreground"
          >
            <TextWrap />
          </IconButton>
        ) : null}
        {state.kind === 'markdown' && onModeChange ? (
          <IconButton
            size="xs"
            label="Preview Markdown"
            aria-pressed={state.mode === 'preview'}
            onClick={() => onModeChange(state.mode === 'preview' ? 'source' : 'preview')}
            className="text-muted-foreground"
          >
            <Eye />
          </IconButton>
        ) : null}
        <CopyButton text={view.path} label="Copy path" className="text-muted-foreground" />
        {canOpen ? (
          <IconButton size="xs" label={`Open in ${editor}`} onClick={onOpenInEditor} className="text-muted-foreground">
            <SquareArrowOutUpRight />
          </IconButton>
        ) : null}
      </div>

      {state.kind === 'text' && state.plain ? (
        <p role="status" className="shrink-0 px-3 py-2 text-xs text-muted-foreground">
          Lines {thousands(state.plain.from)}–{thousands(state.plain.to)} of a large file, as plain text.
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
          <ViewerMessage>Deleted from the workspace.</ViewerMessage>
        ) : state.kind === 'binary' ? (
          <ViewerMessage>Binary file, {state.detail}.</ViewerMessage>
        ) : state.kind === 'outside' ? (
          <ViewerMessage>Outside this Session's workspace.</ViewerMessage>
        ) : (
          <ViewerMessage>
            <CircleAlert className="size-4 text-destructive" />
            <span>{state.message}</span>
            {onRetry ? (
              <Button variant="ghost" size="sm" onClick={onRetry}>
                Retry
              </Button>
            ) : null}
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
    <div
      data-slot="file-lines"
      style={gutter}
      className={cn('py-1 font-mono text-chat-code text-chat-code-foreground', !wrap && 'w-max min-w-full')}
    >
      {lines.map((line) => {
        const marked = !!highlight && line.number >= highlight.from && line.number <= highlight.to
        return (
          <div
            key={line.number}
            data-highlighted={marked || undefined}
            aria-current={marked && line.number === highlight?.from ? 'location' : undefined}
            className={cn('flex', marked && 'bg-accent')}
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

function ViewerMessage({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-full min-h-40 items-center justify-center gap-2 px-6 text-center text-row text-muted-foreground">
      {children}
    </div>
  )
}
