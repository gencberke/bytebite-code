import { Fragment, createContext, useCallback, useMemo, useState, type ReactNode } from 'react'
import { ImageDialog } from './image-preview'

type Gallery = {
  register(button: HTMLButtonElement, preview: ReactNode): () => void
  open(button: HTMLButtonElement): void
}
export const ImageGalleryContext = createContext<Gallery | undefined>(undefined)

type Selection = { step: number; opener: HTMLButtonElement; current: HTMLButtonElement; preview: ReactNode }

/** Keep originals lazy. The timeline can prepend history, so mount order isn't reading order. */
export function useImageGallery() {
  const [pictures] = useState(() => new Map<HTMLButtonElement, ReactNode>())
  const [selection, select] = useState<Selection>()
  const gallery = useMemo<Gallery>(
    () => ({
      register(button, preview) {
        pictures.set(button, preview)
        return () => {
          pictures.delete(button)
        }
      },
      open(button) {
        select({ step: 0, opener: button, current: button, preview: pictures.get(button) })
      }
    }),
    [pictures]
  )

  function move(direction: 1 | -1) {
    select((previous) => {
      if (!previous) return
      const buttons = [...pictures.keys()].sort((a, b) =>
        a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1
      )
      const index = buttons.indexOf(previous.current)
      if (buttons.length < 2 || index < 0) return previous
      const current = buttons[(index + direction + buttons.length) % buttons.length]!
      return { ...previous, step: previous.step + 1, current, preview: pictures.get(current) }
    })
  }

  return {
    gallery,
    closeGallery: useCallback(() => select(undefined), []),
    dialog: selection && (
      <ImageDialog
        onClose={() => select(undefined)}
        onMove={move}
        returnFocus={() => selection.opener.focus({ preventScroll: true })}
      >
        <Fragment key={selection.step}>{selection.preview}</Fragment>
      </ImageDialog>
    )
  }
}
