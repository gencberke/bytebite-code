import { ImageDialog, ZoomableImage } from '@/components/attachments/image-preview'
import { ExclamationMarkCircleIcon, ExternalLinkIcon, EyeIcon, TextWrapIcon } from '@/components/ui/icons'
import { useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react'
import { FileMarkdownPreview } from './file-markdown-preview'
import { CopyButton } from '@/components/session-timeline/copy-button'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { PendingIcon } from '@/components/ui/pending-icon'
import { cn } from '@/lib/class-names'
import { deferComponent } from '@/lib/defer-component'
import { pathParts } from '@/lib/path-names'
import type { FileCodePosition, FileLineView, FileViewerView } from './files-view'

const FileCodeView = deferComponent(
  () => import('./file-code-view').then(({ FileCodeView }) => FileCodeView),
  <PendingIcon />
)

type FileViewerProps = {
  view: FileViewerView
  onWrapChange?: (wrap: boolean) => void
  onModeChange?: (mode: 'source' | 'preview') => void
  onOpenInEditor?: () => void
  onRetry?: () => void
  position?: FileCodePosition
}

const thousands = (value: number) => value.toLocaleString('en-US')

/** Read-only workspace preview with the path and its available file actions. */
export function FileViewer({ view, onWrapChange, onModeChange, onOpenInEditor, onRetry, position }: FileViewerProps) {
  const { state } = view
  const { folder: folders, separator, name } = pathParts(view.path)
  const canOpen = state.kind !== 'deleted' && state.kind !== 'loading' && view.canOpen !== false && !!onOpenInEditor
  const mode = state.kind === 'markdown' || state.kind === 'complete' ? state.mode : undefined
  const code = state.kind === 'complete' && state.mode !== 'preview' ? state : undefined
  const showsText = !!code || state.kind === 'text' || mode === 'source'
  const body = useRef<HTMLDivElement>(null)
  const latest = useRef(position)
  latest.current = position
  const plainFrom = state.kind === 'text' ? state.plain?.from : undefined
  const plainTo = state.kind === 'text' ? state.plain?.to : undefined
  const plainReveal = position?.reveal
  const plainLine = state.kind === 'text' && plainReveal !== undefined ? state.highlight?.from : undefined
  useLayoutEffect(() => {
    const node = body.current
    const current = latest.current
    if (!node || plainFrom === undefined || plainTo === undefined) return
    const anchor = current?.anchor
    const line = plainLine ?? anchor?.line
    if (!line) return
    const row = node.querySelector<HTMLElement>(`[data-file-line="${Math.min(plainTo, Math.max(plainFrom, line))}"]`)
    if (row) node.scrollTop = row.offsetTop + (plainLine ? -node.clientHeight / 2 : (anchor?.offset ?? 0))
    node.scrollLeft = anchor?.left ?? 0
    if (plainLine) current?.remember(anchor, plainReveal)
  }, [plainFrom, plainTo, plainLine, plainReveal, view.wrap])
  const editor = view.editor === 'default app' ? 'the default app' : view.editor

  return (
    <div data-slot="file-viewer" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="flex h-control-md shrink-0 items-center gap-1 border-b border-border pr-1.5 pl-3 text-xs">
        <p title={view.path} className="flex min-w-0 flex-1 items-baseline">
          <span className="min-w-0 truncate text-muted-foreground">{folders}</span>
          <span className="max-w-full shrink-0 truncate text-foreground">
            {separator ? <span className="text-muted-foreground">{separator}</span> : null}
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
            <TextWrapIcon />
          </IconButton>
        ) : null}
        {mode && onModeChange ? (
          <IconButton
            size="xs"
            label="Preview Markdown"
            aria-pressed={mode === 'preview'}
            onClick={() => onModeChange(mode === 'preview' ? 'source' : 'preview')}
            className="text-muted-foreground"
          >
            <EyeIcon />
          </IconButton>
        ) : null}
        <CopyButton text={view.path} label="Copy path" className="text-muted-foreground" />
        {canOpen ? (
          <IconButton size="xs" label={`Open in ${editor}`} onClick={onOpenInEditor} className="text-muted-foreground">
            <ExternalLinkIcon />
          </IconButton>
        ) : null}
      </div>

      {state.kind === 'text' && state.plain ? (
        <p role="status" className="shrink-0 px-3 py-2 text-xs text-muted-foreground">
          Lines {thousands(state.plain.from)}–{thousands(state.plain.to)} of a large file, as plain text.
        </p>
      ) : null}

      {view.notices?.map((notice) => (
        <p key={notice} role="status" className="shrink-0 px-3 py-2 text-xs text-muted-foreground">
          {notice}
        </p>
      ))}
      {code ? (
        <FileCodeView
          path={view.path}
          text={code.text}
          wrap={view.wrap}
          highlight={code.highlight}
          total={code.total}
          position={position}
        />
      ) : (
        <div
          ref={body}
          className="relative min-h-0 flex-1 overflow-auto bg-editor-surface text-foreground"
          onScroll={(event) => {
            if (plainFrom === undefined) return
            const node = event.currentTarget
            const row = [...node.querySelectorAll<HTMLElement>('[data-file-line]')].find(
              (line) => line.offsetTop + line.offsetHeight > node.scrollTop
            )
            if (row)
              position?.remember({
                line: Number(row.dataset.fileLine),
                offset: node.scrollTop - row.offsetTop,
                left: node.scrollLeft
              })
          }}
        >
          {state.kind === 'text' ? (
            <CodeLines lines={state.lines} wrap={view.wrap} highlight={state.highlight} plain={!!state.plain} />
          ) : state.kind === 'complete' ? (
            <FileMarkdownPreview text={state.text} />
          ) : state.kind === 'markdown' ? (
            state.mode === 'source' ? (
              <CodeLines lines={state.source} wrap={view.wrap} />
            ) : (
              <FileMarkdownPreview text={state.text} />
            )
          ) : state.kind === 'image' ? (
            <FilePicture key={view.path} name={name} image={state} />
          ) : state.kind === 'loading' ? (
            <ViewerMessage>
              <PendingIcon />
              Loading file
            </ViewerMessage>
          ) : state.kind === 'deleted' ? (
            <ViewerMessage>Deleted from the workspace.</ViewerMessage>
          ) : state.kind === 'binary' ? (
            <ViewerMessage>Binary file, {state.detail}.</ViewerMessage>
          ) : state.kind === 'outside' ? (
            <ViewerMessage>Outside this session's workspace.</ViewerMessage>
          ) : state.kind === 'message' && state.editor ? (
            <ViewerMessage>
              <span>{state.message}</span>
              {canOpen ? (
                <Button variant="ghost" size="sm" onClick={onOpenInEditor}>
                  Open in {editor}
                </Button>
              ) : null}
            </ViewerMessage>
          ) : state.kind === 'message' && !state.retry ? (
            <ViewerMessage>{state.message}</ViewerMessage>
          ) : (
            <ViewerMessage>
              <ExclamationMarkCircleIcon className="size-4 text-destructive" />
              <span>{state.message}</span>
              {onRetry ? (
                <Button variant="ghost" size="sm" onClick={onRetry}>
                  Retry
                </Button>
              ) : null}
            </ViewerMessage>
          )}
        </div>
      )}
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
            data-file-line={line.number}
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

function FilePicture({ name, image }: { name: string; image: Extract<FileViewerView['state'], { kind: 'image' }> }) {
  const [open, setOpen] = useState(false)
  const blob = 'blob' in image ? image.blob : undefined
  const [objectUrl, setObjectUrl] = useState<string>()
  useLayoutEffect(() => {
    if (!blob) return
    const url = URL.createObjectURL(blob)
    setObjectUrl(url)
    return () => URL.revokeObjectURL(url)
  }, [blob])
  const src = 'url' in image ? image.url : objectUrl
  const trigger = useRef<HTMLButtonElement>(null)
  return (
    <figure className="flex flex-col items-center gap-2 p-4">
      {/* ui-check-ignore raw-button: the file itself opens its expanded preview */}
      <button
        type="button"
        ref={trigger}
        aria-label={`Open image: ${name}`}
        className="max-w-full cursor-zoom-in rounded-md focus-ring"
        onClick={() => setOpen(true)}
      >
        <img src={src} alt={name} className="max-h-96 max-w-full rounded-md object-contain" />
      </button>
      <figcaption className="text-xs text-muted-foreground tabular-nums">{image.detail}</figcaption>
      {open && src && (
        <ImageDialog onClose={() => setOpen(false)} returnFocus={() => trigger.current?.focus()}>
          <ZoomableImage src={src} alt={name} detail={image.detail} />
        </ImageDialog>
      )}
    </figure>
  )
}
