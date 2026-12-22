import { ImageGalleryContext } from './image-gallery'
import { ImageDialog, ZoomableImage } from './image-preview'
import { type ReactNode, useContext, useEffect, useEffectEvent, useRef, useState } from 'react'
import { useNearScrollView } from '@/lib/near-scroll-view'
import { cn } from '@/lib/class-names'
import { ExclamationMarkCircleIcon, FileDocumentIcon, ImageSquareIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import { PendingIcon } from '@/components/ui/pending-icon'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import type { AttachmentDetailView, EditorAttemptView } from './attachment-view'
import { CopyButton } from '@/components/session-timeline/copy-button'

export function AttachmentFeedback({
  items,
  reason,
  onRetry
}: {
  items: AttachmentDetailView[]
  reason?: string
  onRetry(id: string): void
}) {
  const pending = items.filter((item) => item.status === 'preparing')
  const failed = items.filter((item) => item.status === 'error')
  if (!pending.length && !failed.length && !reason) return null
  return (
    <div
      data-slot="attachment-feedback"
      className="flex flex-col gap-1.5 px-1 py-1 text-xs text-muted-foreground"
      role="status"
    >
      {pending.length ? (
        <span className="flex items-center gap-2">
          <PendingIcon className="size-3.5" />
          Preparing {pending.length === 1 ? pending[0]!.name : `${pending.length} attachments`}…
        </span>
      ) : null}
      {failed.map((item) => (
        <div key={item.id} className="flex items-start gap-2 text-destructive">
          <ExclamationMarkCircleIcon className="mt-0.5 size-3.5 shrink-0" />
          <span className="min-w-0 flex-1 break-words">
            {item.name}: {item.error}
          </span>
          <Button variant="outline" size="xs" aria-label={`Retry ${item.name}`} onClick={() => onRetry(item.id)}>
            Retry
          </Button>
        </div>
      ))}
      {reason ? <span>{reason}</span> : null}
    </div>
  )
}

type MessageThumbnail = (id: string, show: (url: string) => void) => (() => void) | undefined

export function SentImage({
  item,
  onThumbnail,
  compact
}: {
  item: AttachmentDetailView
  onThumbnail?: MessageThumbnail
  compact?: boolean
}) {
  const tile = useRef<HTMLSpanElement>(null)
  const near = useNearScrollView(tile, !!onThumbnail)
  const [url, setUrl] = useState<string>()
  const request = useEffectEvent(() => onThumbnail?.(item.id, setUrl))
  useEffect(() => {
    if (!near) return
    const release = request()
    return () => {
      release?.()
      setUrl(undefined)
    }
  }, [near, item.id])

  const src = item.previewUrl ?? url
  return (
    <span
      ref={tile}
      className={cn(
        'flex items-center justify-center',
        compact ? 'size-4 shrink-0 text-muted-foreground' : 'h-36 w-56 max-w-full'
      )}
    >
      {src ? (
        <img src={src} alt="" className="size-full object-contain" />
      ) : compact ? (
        <ImageSquareIcon className="size-4" />
      ) : (
        <span className="flex min-w-0 items-center gap-2 px-3 text-xs text-chat-foreground-faint">
          <ImageSquareIcon className="size-4 shrink-0" />
          <span className="truncate">{item.name}</span>
        </span>
      )}
    </span>
  )
}

export function SavedAttachments({
  items,
  onInspect,
  renderImage,
  onThumbnail
}: {
  items: AttachmentDetailView[]
  onInspect(id: string): void
  renderImage?: (item: AttachmentDetailView) => ReactNode
  onThumbnail?: MessageThumbnail
}) {
  const gallery = useContext(ImageGalleryContext)
  if (!items.length) return null
  return (
    <div
      data-slot="saved-attachments"
      className="flex max-w-full flex-wrap items-end justify-end gap-2"
      aria-label="Sent attachments"
    >
      {items.map((item) => (
        // ui-check-ignore raw-button: a thumbnail or two-line file card on the user's surface
        <button
          key={item.id}
          type="button"
          aria-label={`Inspect ${item.name}`}
          title={`${item.name} · ${item.sizeLabel}`}
          ref={(button) => {
            if (button && gallery && item.kind === 'image' && renderImage)
              return gallery.register(button, renderImage(item))
          }}
          onClick={(event) => {
            if (gallery && item.kind === 'image' && renderImage) gallery.open(event.currentTarget)
            else onInspect(item.id)
          }}
          className={cn(
            'relative flex max-w-full items-center gap-2 overflow-hidden rounded-lg bg-chat-user-surface text-left text-chat-foreground-strong focus-ring after:pointer-events-none after:absolute after:inset-0 after:bg-accent after:opacity-0 after:transition-opacity hover:after:opacity-100',
            item.kind === 'file' && 'px-3 py-2'
          )}
        >
          {item.kind === 'image' ? (
            <SentImage item={item} onThumbnail={onThumbnail} />
          ) : (
            <>
              <FileDocumentIcon className="size-4 shrink-0" />
              <span className="flex min-w-0 flex-col">
                <span className="truncate text-xs">{item.name}</span>
                <span className="text-xs text-chat-foreground-faint">{item.sizeLabel}</span>
              </span>
            </>
          )}
        </button>
      ))}
    </div>
  )
}

type PreviewProps = {
  view: AttachmentDetailView
  onRetry?: () => void
  retryLabel?: string
}

export function AttachmentPreview({ onClose, ...props }: PreviewProps & { onClose(): void }) {
  if (props.view.kind === 'image')
    return (
      <ImageDialog onClose={onClose}>
        <AttachmentContent {...props} />
      </ImageDialog>
    )
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <DialogContent className="max-w-2xl">
        <AttachmentContent {...props} />
      </DialogContent>
    </Dialog>
  )
}

export function AttachmentContent({ view, onRetry, retryLabel = 'Retry preparation' }: PreviewProps) {
  const detail = `${view.typeLabel} · ${view.sizeLabel} · ${view.saved ? 'Saved with message' : view.originLabel}`
  if (view.status === 'ready' && view.previewUrl)
    return (
      <ZoomableImage
        src={view.previewUrl}
        alt={`Preview of ${view.name}`}
        title={view.name}
        detail={view.previewNotice ? `${detail} · ${view.previewNotice}` : detail}
      />
    )

  const content = (
    <>
      <DialogHeader>
        <DialogTitle className="break-words pr-6">{view.name}</DialogTitle>
        <DialogDescription>{detail}</DialogDescription>
      </DialogHeader>
      {view.status === 'preparing' ? (
        <p role="status" className="flex items-center gap-2 text-sm text-muted-foreground">
          <PendingIcon />
          Preparing attachment…
        </p>
      ) : view.status === 'error' ? (
        <div role="alert" className="space-y-3">
          <p className="text-sm text-destructive">{view.error}</p>
          {onRetry ? (
            <Button variant="outline" onClick={onRetry}>
              {retryLabel}
            </Button>
          ) : null}
        </div>
      ) : (
        <>
          {view.text ? (
            <pre
              aria-label="Prepared attachment text"
              className="surface-inset max-h-96 overflow-auto p-3 font-mono text-chat-code whitespace-pre-wrap text-chat-code-foreground"
            >
              {view.text}
            </pre>
          ) : (
            <p className="text-sm text-muted-foreground">No preview is available for this attachment.</p>
          )}
          {view.previewNotice ? <p className="text-xs text-muted-foreground">{view.previewNotice}</p> : null}
        </>
      )}
    </>
  )
  // Only the picture itself pans. A long filename or error still needs a
  // scrollable surface, including the Retry action below the error.
  return view.kind === 'image' ? (
    <div className="grid max-h-full w-full max-w-lg gap-4 overflow-y-auto wrap-anywhere">{content}</div>
  ) : content
}

export function EditorAttemptNotice({ view, onRetry }: { view: EditorAttemptView; onRetry(): void }) {
  return (
    <div
      data-slot="editor-attempt"
      data-editor-status={view.status}
      role="status"
      className="surface-card flex flex-wrap items-center gap-2 px-3 py-2 text-xs text-muted-foreground"
    >
      {view.status === 'pending' ? (
        <PendingIcon className="size-3.5" />
      ) : view.status === 'error' ? (
        <ExclamationMarkCircleIcon className="size-3.5 text-destructive" />
      ) : (
        <FileDocumentIcon className="size-3.5" />
      )}
      <span className="min-w-0 flex-1 break-words">
        {view.status === 'pending'
          ? view.editor
            ? `Opening in ${view.editor}…`
            : 'Opening file…'
          : view.status === 'success'
            ? (view.notice ?? (view.editor ? `Opened in ${view.editor}` : 'The editor was asked to open the file.'))
            : view.error}
        <span className="block font-mono text-xs">{view.target}</span>
      </span>
      <CopyButton text={view.target} label="Copy file target" />
      {view.status === 'error' ? (
        <Button variant="outline" size="xs" onClick={onRetry}>
          Retry editor
        </Button>
      ) : null}
    </div>
  )
}
