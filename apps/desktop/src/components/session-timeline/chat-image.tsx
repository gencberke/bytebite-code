// Pending GEN-250 design (not approved): an image in the agent's reply. Today's Markdown renders
// an image as a bare element; adopted, this replaces it in `chat-markdown.tsx`.
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import type { ChatImageView } from './pending-turn-view'

/**
 * A thumbnail in the reading column: at most 240px tall and never wider than the column, with
 * its natural ratio reserved before it loads. The picture is the control; a wash laid over it
 * answers the pointer and the focus ring marks it for the keyboard.
 */
export function ChatImageThumbnail({ image, onOpen }: { image: ChatImageView; onOpen: () => void }) {
  return (
    // ui-check-ignore raw-button: the thumbnail itself is the control
    <button
      type="button"
      data-slot="chat-image"
      onClick={onOpen}
      aria-label={`Open image: ${image.alt}`}
      className="relative my-2 block max-w-full self-start overflow-hidden rounded-lg bg-chat-code-surface focus-ring after:pointer-events-none after:absolute after:inset-0 after:bg-accent after:opacity-0 after:transition-opacity hover:after:opacity-100"
    >
      <img
        src={image.src}
        alt=""
        width={image.width}
        height={image.height}
        className="block h-auto max-h-60 w-auto max-w-full object-contain"
      />
    </button>
  )
}

/** The image at its full size within the window, named by its alternative text and file. */
export function ChatImagePreview({ image, onClose }: { image: ChatImageView; onClose: () => void }) {
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <DialogContent className="sm:max-w-4xl">
        <DialogHeader>
          <DialogTitle className="pr-6 break-words">{image.alt}</DialogTitle>
          <DialogDescription className="font-mono text-xs">
            {image.name} · {image.width} × {image.height}
          </DialogDescription>
        </DialogHeader>
        <img
          src={image.src}
          alt={image.alt}
          width={image.width}
          height={image.height}
          className="surface-inset h-auto max-h-160 w-full object-contain"
        />
      </DialogContent>
    </Dialog>
  )
}
