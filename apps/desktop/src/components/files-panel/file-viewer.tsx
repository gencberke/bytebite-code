import { FileMedia } from './file-media'
import { FileTable } from './file-table'
import { DocumentPreview } from './document-preview'
import { type OpenedPage, ChatPage, OpenPageContext, PageScopeContext } from '@/components/session-timeline/chat-page'
import { ImageDialog, ZoomableImage } from '@/components/attachments/image-preview'
import {
  ExpandIcon,
  XIcon,
  GlobeIcon,
  GridIcon,
  ExclamationMarkCircleIcon,
  ExternalLinkIcon,
  EyeIcon,
  TextWrapIcon
} from '@/components/ui/icons'
import { useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from 'react'
import { FileMarkdownPreview } from './file-markdown-preview'
import { CopyButton } from '@/components/session-timeline/copy-button'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { PendingIcon } from '@/components/ui/pending-icon'
import { cn } from '@/lib/class-names'
import { usesAppFrame } from '@/lib/desktop-platform'
import { deferComponent } from '@/lib/defer-component'
import { pathParts } from '@/lib/path-names'
import type { FileCodePosition, FileLineView, FileViewerView, ReadDocumentRange } from './files-view'

const FileCodeView = deferComponent(
  () => import('./file-code-view').then(({ FileCodeView }) => FileCodeView),
  <PendingIcon />
)

type FileViewerProps = {
  sessionId?: string
  readRange?: ReadDocumentRange
  mediaUrl?: (sessionId: string, path: string, revision: string) => string
  openPage?: (sessionId: string, path: string) => Promise<OpenedPage>
  view: FileViewerView
  onWrapChange?: (wrap: boolean) => void
  onTableSourceChange?: (show: boolean) => void
  onModeChange?: (mode: 'source' | 'preview') => void
  onOpenInEditor?: () => void
  onRetry?: () => void
  position?: FileCodePosition
}

const thousands = (value: number) => value.toLocaleString('en-US')

/** Read-only workspace preview with the path and its available file actions. */
export function FileViewer({
  sessionId,
  readRange,
  mediaUrl,
  openPage,
  view,
  onWrapChange,
  onTableSourceChange,
  onModeChange,
  onOpenInEditor,
  onRetry,
  position
}: FileViewerProps) {
  const { state } = view
  const dialog = useRef<HTMLDialogElement>(null)
  const expand = useRef<HTMLButtonElement>(null)
  const [expanded, setExpanded] = useState(false)
  const [showTools, setShowTools] = useState(false)
  const idle = useRef<number | undefined>(undefined)
  useLayoutEffect(() => () => window.clearTimeout(idle.current), [])
  const revealTools = () => {
    setShowTools(true)
    window.clearTimeout(idle.current)
    idle.current = window.setTimeout(() => setShowTools(false), 1800)
  }
  const immersive = expanded && state.kind === 'preview' && state.format !== 'xlsx'
  useLayoutEffect(() => {
    if (!expanded) return
    const viewer = dialog.current!
    const content =
      viewer.querySelector<HTMLElement>('video, audio, iframe, [data-page-viewport], [data-table-viewport]') ??
      viewer.querySelector<HTMLElement>('.overflow-auto')
    if (content) {
      if (content.tabIndex < 0) content.tabIndex = -1
      content.focus({ preventScroll: true })
    }
  }, [expanded])
  const [page, setPage] = useState(false)
  const [picture, setPicture] = useState(false)
  const html = sessionId && openPage && state.kind === 'complete' && /\.html?$/i.test(view.path)
  const showingPage = html && page
  const openHtml = useMemo(
    () => (sessionId && openPage ? (path: string) => openPage(sessionId, path) : undefined),
    [sessionId, openPage]
  )
  const expandable = ['text', 'complete', 'markdown', 'table', 'image', 'preview'].includes(state.kind)
  const { folder: folders, separator, name } = pathParts(view.path)
  const canOpen = state.kind !== 'deleted' && state.kind !== 'loading' && view.canOpen !== false && !!onOpenInEditor
  const mode = state.kind === 'markdown' || state.kind === 'complete' ? state.mode : undefined
  const code = state.kind === 'complete' && state.mode !== 'preview' ? state : undefined
  const showsText = !showingPage && (!!code || state.kind === 'text' || mode === 'source')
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
    const shown = Math.min(plainTo, Math.max(plainFrom, line))
    const row = node.querySelector<HTMLElement>(`[data-file-line="${shown}"]`)
    const offset = plainLine ? -node.clientHeight / 2 : (anchor?.offset ?? 0)
    if (row) node.scrollTop = row.offsetTop + offset
    node.scrollLeft = anchor?.left ?? 0
    if (plainLine) current?.remember({ line: shown, offset: row ? offset : 0, left: node.scrollLeft }, plainReveal)
  }, [plainFrom, plainTo, plainLine, plainReveal, view.wrap])
  const editor = view.editor === 'default app' ? 'the default app' : view.editor

  return (
    <dialog
      ref={dialog}
      data-slot="file-viewer"
      role={expanded ? 'dialog' : 'region'}
      aria-modal={expanded || undefined}
      aria-label={name}
      onClick={(event) => {
        if (expanded && event.target === event.currentTarget) dialog.current?.close()
      }}
      onClose={() => {
        setExpanded(false)
        expand.current?.focus()
      }}
      onPointerMove={(event) => {
        if (expanded && !event.buttons) revealTools()
      }}
      onKeyDown={(event) => {
        if (!expanded) return
        event.stopPropagation()
        if (event.key === 'Escape' && !event.nativeEvent.isComposing) {
          event.preventDefault()
          dialog.current?.close()
        }
        if (event.key === 'Tab') revealTools()
      }}
      className={cn(
        'm-0 flex min-h-0 min-w-0 max-h-none max-w-none flex-1 flex-col overflow-hidden bg-editor-surface p-0 text-foreground',
        expanded ? 'fixed inset-0 size-full border-0 bg-scrim p-12 shadow-none backdrop:bg-scrim' : 'static w-full',
        immersive && 'dark'
      )}
    >
      <div
        className={
          expanded
            ? 'dark absolute inset-x-0 top-0 z-10 flex justify-center text-foreground'
            : 'flex h-control-md shrink-0 items-center gap-1 border-b border-border pr-1.5 pl-3 text-xs'
        }
      >
        {!expanded && (
          <>
            <p title={view.path} className="flex min-w-0 flex-1 items-baseline">
              <span className="min-w-0 truncate text-muted-foreground">{folders}</span>
              <span className="max-w-full shrink-0 truncate text-foreground">
                {separator ? <span className="text-muted-foreground">{separator}</span> : null}
                {name}
              </span>
            </p>
            {html && !expanded && (
              <IconButton size="xs" label="Preview HTML" aria-pressed={page} onClick={() => setPage(!page)}>
                <GlobeIcon />
              </IconButton>
            )}
            {onTableSourceChange && view.canToggleTable && (
              <IconButton
                size="xs"
                label="Preview table"
                aria-pressed={state.kind === 'table'}
                onClick={() => onTableSourceChange(state.kind === 'table')}
                className="text-muted-foreground"
              >
                <GridIcon />
              </IconButton>
            )}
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
              <IconButton
                size="xs"
                label={`Open in ${editor}`}
                onClick={onOpenInEditor}
                className="text-muted-foreground"
              >
                <ExternalLinkIcon />
              </IconButton>
            ) : null}
          </>
        )}
        {expanded && (
          <p
            className={cn(
              'pointer-events-none absolute inset-x-0 top-0 truncate bg-linear-to-b from-scrim to-transparent px-16 pt-3 pb-8 text-center text-sm font-medium transition-opacity motion-reduce:transition-none',
              usesAppFrame && 'mx-window-controls',
              !showTools && 'can-hover:opacity-0'
            )}
          >
            {name}
          </p>
        )}
        {(expanded || expandable) && (
          <IconButton
            ref={expand}
            size={expanded ? 'md' : 'xs'}
            className={
              expanded
                ? cn('absolute top-3 right-3 z-10 rounded-full bg-scrim text-foreground', usesAppFrame && 'mr-window-controls')
                : 'text-muted-foreground'
            }
            label={expanded ? 'Return to side panel' : 'Expand file'}
            onClick={() => {
              if (expanded) dialog.current?.close()
              else if (state.kind === 'image') setPicture(true)
              else {
                dialog.current?.showModal()
                setExpanded(true)
                revealTools()
              }
            }}
          >
            {expanded ? <XIcon /> : <ExpandIcon />}
          </IconButton>
        )}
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
      {showingPage ? (
        <PageScopeContext.Provider value={sessionId}>
          <OpenPageContext.Provider value={openHtml}>
            <ChatPage path={view.path} fill onEscape={() => dialog.current?.close()}>
              {name}
            </ChatPage>
          </OpenPageContext.Provider>
        </PageScopeContext.Provider>
      ) : code ? (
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
          className={cn('relative min-h-0 flex-1 text-foreground', !immersive && 'bg-editor-surface overflow-auto')}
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
          {state.kind === 'preview' && sessionId ? (
            state.format === 'audio' || state.format === 'video' ? (
              <FileMedia
                key={state.location.revision}
                location={state.location}
                video={state.format === 'video'}
                name={name}
                src={mediaUrl?.(sessionId, view.path, state.location.revision) ?? ''}
                retry={onRetry}
              />
            ) : (
              <DocumentPreview
                expanded={expanded}
                showTools={showTools}
                key={state.location.revision}
                view={state}
                path={view.path}
                sessionId={sessionId}
                readRange={readRange}
                retry={onRetry}
              />
            )
          ) : state.kind === 'preview' ? (
            <ViewerMessage>Preview unavailable.</ViewerMessage>
          ) : state.kind === 'table' ? (
            <FileTable rows={state.rows} truncated={state.truncated} />
          ) : state.kind === 'text' ? (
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
            <FilePicture
              key={view.path}
              name={name}
              image={state}
              expanded={picture}
              close={() => {
                setPicture(false)
                expand.current?.focus()
              }}
            />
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
    </dialog>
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

function FilePicture({
  name,
  image,
  expanded,
  close
}: {
  expanded: boolean
  close: () => void
  name: string
  image: Extract<FileViewerView['state'], { kind: 'image' }>
}) {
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
      {(open || expanded) && src && (
        <ImageDialog
          onClose={() => (expanded ? close() : setOpen(false))}
          returnFocus={() => {
            if (!expanded) trigger.current?.focus()
          }}
        >
          <ZoomableImage src={src} alt={name} detail={image.detail} />
        </ImageDialog>
      )}
    </figure>
  )
}
