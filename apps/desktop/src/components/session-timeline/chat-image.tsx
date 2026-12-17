import type { Ref } from 'react'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import type { ChatImageView } from './pending-turn-view'

/**
 * A thumbnail in the reading column: at most 240px tall and never wider than the column, with
 * its natural ratio reserved before it loads. The picture is the control; a wash laid over it
 * answers the pointer and the focus ring marks it for the keyboard.
 */
export function ChatImageThumbnail({
  image,
  onOpen,
  ref
}: {
  image: ChatImageView
  onOpen: () => void
  ref?: Ref<HTMLButtonElement>
}) {
  return (
    // ui-check-ignore raw-button: the thumbnail itself is the control
    <button
      ref={ref}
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
export function ChatImagePreview({
  image,
  onClose,
  returnFocus
}: {
  image: ChatImageView
  onClose: () => void
  returnFocus?: () => void
}) {
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <DialogContent
        className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-4xl"
        onKeyDown={(event) => event.stopPropagation()}
        onCloseAutoFocus={
          returnFocus &&
          ((event) => {
            event.preventDefault()
            returnFocus()
          })
        }
      >
        <DialogHeader>
          <DialogTitle className="pr-6 break-words">{image.alt}</DialogTitle>
          <DialogDescription className="break-words font-mono text-xs">
            {image.name} · {image.width} × {image.height}
          </DialogDescription>
        </DialogHeader>
        <img
          src={image.src}
          alt={image.alt}
          width={image.width}
          height={image.height}
          className="surface-inset h-auto max-h-[calc(100dvh-10rem)] w-full object-contain"
        />
      </DialogContent>
    </Dialog>
  )
}
