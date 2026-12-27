import { useRef, useState, type ReactNode } from 'react'
import { FileUploadIcon } from '@/components/ui/icons'
import { isMacPlatform } from '@/lib/platform-keys'

function isPasteAsTextShortcut(event: {
  key: string
  code?: string
  metaKey: boolean
  ctrlKey: boolean
  altKey: boolean
  shiftKey: boolean
}) {
  const key = event.key.toLowerCase()
  const isV = /^[a-z]$/.test(key) ? key === 'v' : event.code === 'KeyV'
  return (
    isV &&
    event.shiftKey &&
    !event.altKey &&
    (isMacPlatform ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey)
  )
}

/** Routes browser files and paste; the source owns preparation and platform effects. */
export function AttachmentIntake({
  children,
  onFiles,
  onTextPaste,
  nativeDragging = false,
  preview = false
}: {
  children: ReactNode
  onFiles?(origin: 'drop' | 'paste', files: File[]): void
  onTextPaste?: (text: string) => boolean
  nativeDragging?: boolean
  preview?: boolean
}) {
  const depth = useRef(0)
  const bypassTextAttachment = useRef(false)
  const [dragging, setDragging] = useState(false)
  return (
    <div
      className="relative"
      data-slot="attachment-intake"
      onKeyDownCapture={(event) => {
        if (isPasteAsTextShortcut(event)) bypassTextAttachment.current = true
      }}
      onDragEnter={(event) => {
        if (onFiles && event.dataTransfer.types.includes('Files')) {
          event.preventDefault()
          depth.current++
          setDragging(true)
        }
      }}
      onDragOver={(event) => {
        if (onFiles && event.dataTransfer.types.includes('Files')) {
          event.preventDefault()
          event.dataTransfer.dropEffect = 'copy'
        }
      }}
      onDragLeave={(event) => {
        if (!depth.current) return
        event.preventDefault()
        if (--depth.current <= 0) {
          depth.current = 0
          setDragging(false)
        }
      }}
      onDrop={(event) => {
        // Leave text moves and copies to the editor, including its native Undo history.
        const files = Array.from(event.dataTransfer.files)
        if (
          !files.length &&
          !event.dataTransfer.types.includes('Files') &&
          event.target instanceof Element &&
          event.target.matches('textarea') &&
          event.dataTransfer.types.includes('text/plain')
        )
          return
        event.preventDefault()
        depth.current = 0
        setDragging(false)
        if (files.length) onFiles?.('drop', files)
      }}
      onPaste={(event) => {
        const inlineOnly = bypassTextAttachment.current
        bypassTextAttachment.current = false
        const files = Array.from(event.clipboardData.files)
        if (files.length && onFiles) {
          event.preventDefault()
          onFiles('paste', files)
        } else if (!inlineOnly && onTextPaste?.(event.clipboardData.getData('text/plain'))) {
          event.preventDefault()
        }
      }}
    >
      {children}
      {dragging || nativeDragging || preview ? (
        <div
          data-slot="attachment-drop-overlay"
          // ui-check-ignore box: a drop target is attention, so it keeps its dashed edge
          className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center gap-2 rounded-xl border border-dashed border-ring bg-background/95 text-sm font-medium text-foreground"
        >
          <FileUploadIcon className="size-4" />
          Drop files to attach
        </div>
      ) : null}
    </div>
  )
}
