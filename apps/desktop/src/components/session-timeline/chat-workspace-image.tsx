import { ImageGalleryContext } from '@/components/attachments/image-gallery'
import { createContext, useContext, useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { fileNameOf } from '@/lib/path-names'
import { ChatImageContent, ChatImagePreview, ChatImageThumbnail } from './chat-image'
import { windowsDriveHref } from './file-reference'
import type { ChatImageView } from './pending-turn-view'

type ImageSource = {
  subscribe(listener: () => void): () => void
  read(path: string): Omit<ChatImageView, 'alt'> | undefined
  load(path: string): void
}
export const ChatImageContext = createContext<ImageSource | undefined>(undefined)

const unsubscribe = () => () => undefined
const urlOrShare = /^\s*(?:[a-z][a-z0-9+.-]*:|[/\\]{2})/i
const nonLocal = (value: string) => urlOrShare.test(value) && !windowsDriveHref.test(value)

function imagePath(url: string) {
  if (nonLocal(url) || /^\s*#/.test(url)) return
  try {
    const path = decodeURIComponent(url)
    if (path && !nonLocal(path) && !path.includes('\0') && !path.includes('://')) return path
  } catch {
    // A malformed escape is not a workspace path.
  }
}

export function ChatWorkspaceImage({ src, alt }: { src?: string; alt?: string }) {
  const gallery = useContext(ImageGalleryContext)
  const source = useContext(ChatImageContext)
  const path = imagePath(src ?? '')
  const basename = path && fileNameOf(path)
  const label = alt || basename || 'Image'
  const image = useSyncExternalStore(source?.subscribe ?? unsubscribe, () => (path ? source?.read(path) : undefined))
  const [open, setOpen] = useState(false)
  const thumbnail = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    setOpen(false)
  }, [path, image])
  useEffect(() => {
    if (path) source?.load(path)
  }, [path, source])

  if (!image) return <span data-slot={path ? 'chat-image-fallback' : undefined}>{label}</span>
  const view = { ...image, alt: alt || fileNameOf(image.name) || label }
  if (gallery)
    return (
      <ChatImageThumbnail
        ref={(button) => (button ? gallery.register(button, <ChatImageContent key={path} image={view} />) : undefined)}
        image={view}
        onOpen={gallery.open}
      />
    )
  return (
    <>
      <ChatImageThumbnail ref={thumbnail} image={view} onOpen={() => setOpen(true)} />
      {open && (
        <ChatImagePreview image={view} onClose={() => setOpen(false)} returnFocus={() => thumbnail.current?.focus()} />
      )}
    </>
  )
}
