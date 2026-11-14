import { FileText, ImageIcon, ImageOff, Loader2, X } from 'lucide-react'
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
            <button
              type="button"
              aria-label={`Inspect ${attachment.name}`}
              onClick={() => onInspect(attachment.id)}
              className="rounded-md outline-none focus-visible:ring-2 focus-visible:ring-ring"
            >
              <AttachmentChip attachment={attachment} number={index + 1} />
            </button>
          ) : (
            <AttachmentChip attachment={attachment} number={index + 1} />
          )}
          {onRemove ? (
            <button
              type="button"
              aria-label={`Remove ${attachment.name}`}
              onClick={() => onRemove(attachment.id)}
              className="absolute -top-1.5 -right-1.5 flex size-4 items-center justify-center rounded-full border bg-background text-muted-foreground outline-none hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50"
            >
              <X className="size-2.5" />
            </button>
          ) : null}
        </li>
      ))}
    </ul>
  )
}

function AttachmentChip({ attachment, number }: { attachment: AttachmentView; number: number }) {
  const unavailable = attachment.status === 'unavailable'
  const Icon = unavailable ? ImageOff : attachment.kind === 'image' ? ImageIcon : FileText

  return (
    <div
      title={unavailable ? `${attachment.name} is no longer available` : attachment.name}
      className={cn(
        'relative flex size-14 flex-col items-center justify-center gap-1 overflow-hidden rounded-md border bg-chat-canvas text-muted-foreground',
        unavailable && 'border-dashed'
      )}
    >
      {attachment.previewUrl && !unavailable ? (
        <img src={attachment.previewUrl} alt={attachment.name} className="size-full object-cover" />
      ) : attachment.kind === 'image' ? (
        <Icon className="size-4" />
      ) : (
        <>
          <Icon className="size-4" />
          <span className="max-w-12 truncate text-3xs">{attachment.name}</span>
        </>
      )}
      {attachment.kind === 'image' ? (
        <span className="absolute bottom-0.5 left-0.5 rounded-xs bg-background/80 px-0.5 font-mono text-3xs text-foreground">
          #{number}
        </span>
      ) : null}
      {attachment.status === 'pending' ? (
        <span className="absolute inset-0 flex items-center justify-center bg-background/60">
          <Loader2 aria-label="Uploading" className="size-4 animate-spin" />
        </span>
      ) : null}
    </div>
  )
}
