import { FileDocumentIcon, ImageSquareIcon, XIcon } from '@/components/ui/icons'
import { IconButton } from '@/components/ui/icon-button'
import { PendingIcon } from '@/components/ui/pending-icon'
import { cn } from '@/lib/class-names'
import type { AttachmentView } from './composer-view'

type AttachmentChipsProps = {
  attachments: AttachmentView[]
  onRemove?: (id: string) => void
  onInspect?: (id: string) => void
}

/** The row of attachments at the top of the composer. */
export function AttachmentChips({ attachments, onRemove, onInspect }: AttachmentChipsProps) {
  if (attachments.length === 0) return null
  return (
    <ul className="flex flex-wrap gap-2 px-1 pt-1.5 pb-1" aria-label="Attachments">
      {attachments.map((attachment, index) => (
        <li key={attachment.id} className="relative">
          {onInspect ? (
            // ui-check-ignore raw-button: the thumbnail itself is the control; no control height fits a tile
            <button
              type="button"
              aria-label={`Inspect ${attachment.name}`}
              onClick={() => onInspect(attachment.id)}
              className="group/attachment block rounded-md transition-control focus-ring"
            >
              <AttachmentChip attachment={attachment} number={index + 1} />
            </button>
          ) : (
            <AttachmentChip attachment={attachment} number={index + 1} />
          )}
          {onRemove ? (
            <IconButton
              // Opaque fills: it overlaps the thumbnail's corner. The mark stays small; a
              // transparent control-xs square, anchored to its right edge, grows the hit area
              // up, down and inward only, so it never reaches the next tile.
              variant="secondary"
              size="2xs"
              side="top"
              label={`Remove ${attachment.name}`}
              tooltip="Remove"
              onClick={() => onRemove(attachment.id)}
              // ui-check-ignore box: a control keeps its edge where it overlaps the thumbnail
              className="absolute -top-2 -right-2 z-10 rounded-full border text-muted-foreground before:absolute before:top-1/2 before:right-0 before:size-control-xs before:-translate-y-1/2 hover:text-foreground"
            >
              <XIcon className="size-3" />
            </IconButton>
          ) : null}
        </li>
      ))}
    </ul>
  )
}

function AttachmentChip({ attachment, number }: { attachment: AttachmentView; number: number }) {
  const unavailable = attachment.status === 'unavailable'
  const Icon = attachment.kind === 'image' ? ImageSquareIcon : FileDocumentIcon

  return (
    <div
      title={unavailable ? `${attachment.name} is no longer available` : attachment.name}
      className={cn(
        // The user's tint, as on a sent attachment, sets it off from the composer; no edge.
        // Inside the Inspect button a wash, laid over a preview too, answers the pointer.
        'relative flex size-20 flex-col items-center justify-center gap-1 overflow-hidden rounded-md bg-inset text-muted-foreground after:pointer-events-none after:absolute after:inset-0 after:bg-accent after:opacity-0 after:transition-opacity group-hover/attachment:after:opacity-100',
        (!attachment.previewUrl || unavailable) && 'w-24',
        // ui-check-ignore box: a dashed edge marks an attachment that is no longer available
        unavailable && 'border border-dashed'
      )}
    >
      {attachment.previewUrl && !unavailable ? (
        <img src={attachment.previewUrl} alt={attachment.name} className="size-full object-cover" />
      ) : attachment.kind === 'image' ? (
        <Icon className="size-4" />
      ) : (
        <>
          <Icon className="size-4" />
          <span className="max-w-20 truncate text-xs">{attachment.name}</span>
        </>
      )}
      {attachment.kind === 'image' ? (
        <span className="absolute bottom-0.5 left-0.5 rounded-xs bg-background/80 px-0.5 font-mono text-xs text-foreground">
          #{number}
        </span>
      ) : null}
      {attachment.status === 'pending' ? (
        <span className="absolute inset-0 flex items-center justify-center bg-background/60">
          <PendingIcon role="img" aria-hidden={false} aria-label="Uploading" />
        </span>
      ) : null}
    </div>
  )
}
