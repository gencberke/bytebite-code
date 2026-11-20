import { useRef, useState, type ReactNode } from 'react'
import { FilePlus } from 'lucide-react'

/** Routes browser files and paste; the source owns preparation and platform effects. */
export function AttachmentIntake({
  children,
  onFiles,
  onTextPaste,
  nativeDragging = false,
  preview = false
}: {
  children: ReactNode
  onFiles(origin: 'drop' | 'paste', files: File[]): void
  onTextPaste?: (text: string) => boolean
  nativeDragging?: boolean
  preview?: boolean
}) {
  const depth = useRef(0)
  const [dragging, setDragging] = useState(false)
  return (
    <div
      className="relative"
      data-slot="attachment-intake"
      onDragEnter={(event) => {
        if (event.dataTransfer.types.includes('Files')) {
          event.preventDefault()
          depth.current++
          setDragging(true)
        }
      }}
      onDragOver={(event) => {
        if (event.dataTransfer.types.includes('Files')) {
          event.preventDefault()
          event.dataTransfer.dropEffect = 'copy'
        }
      }}
      onDragLeave={(event) => {
        event.preventDefault()
        if (--depth.current <= 0) {
          depth.current = 0
          setDragging(false)
        }
      }}
      onDrop={(event) => {
        event.preventDefault()
        depth.current = 0
        setDragging(false)
        const files = Array.from(event.dataTransfer.files)
        if (files.length) onFiles('drop', files)
      }}
      onPaste={(event) => {
        const files = Array.from(event.clipboardData.files)
        if (files.length) {
          event.preventDefault()
          onFiles('paste', files)
        } else if (onTextPaste?.(event.clipboardData.getData('text/plain'))) {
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
          <FilePlus className="size-4" />
          Drop files to attach
        </div>
      ) : null}
    </div>
  )
}
