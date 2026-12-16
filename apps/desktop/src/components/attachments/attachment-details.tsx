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

export function SavedAttachments({ items, onInspect }: { items: AttachmentDetailView[]; onInspect(id: string): void }) {
  if (!items.length) return null
  return (
    <div
      data-slot="saved-attachments"
      className="flex max-w-full flex-wrap justify-end gap-2"
      aria-label="Sent attachments"
    >
      {items.map((item) => {
        const Icon = item.kind === 'image' ? ImageSquareIcon : FileDocumentIcon
        return (
          // ui-check-ignore raw-button: a two-line attachment card on the user's surface; no control height fits it
          <button
            key={item.id}
            type="button"
            aria-label={`Inspect ${item.name}`}
            onClick={() => onInspect(item.id)}
            // The user's tint sets it off, no edge; a wash laid over it answers the pointer.
            className="relative flex max-w-full items-center gap-2 overflow-hidden rounded-lg bg-chat-user-surface px-3 py-2 text-left text-chat-foreground-strong focus-ring after:pointer-events-none after:absolute after:inset-0 after:bg-accent after:opacity-0 after:transition-opacity hover:after:opacity-100"
          >
            {item.previewUrl ? (
              <img src={item.previewUrl} alt="" className="size-10 rounded-md object-cover" />
            ) : (
              <Icon className="size-4 shrink-0" />
            )}
            <span className="flex min-w-0 flex-col">
              <span className="truncate text-xs">{item.name}</span>
              <span className="text-xs text-chat-foreground-faint">{item.sizeLabel}</span>
            </span>
          </button>
        )
      })}
    </div>
  )
}

export function AttachmentPreview({
  view,
  onClose,
  onRetry,
  retryLabel = 'Retry preparation'
}: {
  view: AttachmentDetailView
  onClose(): void
  onRetry?: () => void
  retryLabel?: string
}) {
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle className="break-words pr-6">{view.name}</DialogTitle>
          <DialogDescription>
            {view.typeLabel} · {view.sizeLabel} · {view.saved ? 'Saved with message' : view.originLabel}
          </DialogDescription>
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
            {view.previewUrl ? (
              <img
                src={view.previewUrl}
                alt={`Preview of ${view.name}`}
                className="surface-inset max-h-96 w-full object-contain"
              />
            ) : view.text ? (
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
      </DialogContent>
    </Dialog>
  )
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
