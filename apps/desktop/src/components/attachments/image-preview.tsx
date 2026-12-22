import { useEffect, useRef, useState, type ReactNode } from 'react'
import { Dialog, DialogContent } from '@/components/ui/dialog'

export function ImageDialog({
  children,
  onClose,
  returnFocus,
  onMove
}: {
  children: ReactNode
  onClose(): void
  returnFocus?: () => void
  onMove?: (direction: 1 | -1) => void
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
        onKeyDown={(event) => {
          event.stopPropagation()
          if (event.metaKey || event.altKey || event.ctrlKey || event.shiftKey) return
          if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
            event.preventDefault()
            onMove?.(event.key === 'ArrowLeft' ? -1 : 1)
          }
        }}
        onCloseAutoFocus={
          returnFocus &&
          ((event) => {
            event.preventDefault()
            returnFocus()
          })
        }
      >
        {children}
      </DialogContent>
    </Dialog>
  )
}

type Point = { x: number; y: number }
const fit = { scale: 1, x: 0, y: 0 }

export function ZoomableImage({ src, alt }: { src: string; alt: string }) {
  const viewport = useRef<HTMLButtonElement>(null)
  const drag = useRef<{ start: Point; moved: boolean } | undefined>(undefined)
  const [view, setView] = useState(fit)

  useEffect(() => {
    const node = viewport.current!
    node.focus({ preventScroll: true })
    // React wheel handlers are passive. Keep pinch/Control-wheel local to the picture.
    function wheel(event: WheelEvent) {
      if (!event.ctrlKey) return
      event.preventDefault()
      zoom(Math.exp(-event.deltaY * 0.01), event)
    }
    node.addEventListener('wheel', wheel, { passive: false })
    return () => node.removeEventListener('wheel', wheel)
  }, [])

  // A portrait picture may occupy only a narrow strip of its object-contain box.
  // Limit panning to the actual pixels, so the picture cannot disappear offscreen.
  function bounds() {
    const node = viewport.current!
    const image = node.querySelector('img')!
    const { clientWidth: width, clientHeight: height } = node
    const ratio = image.naturalWidth / image.naturalHeight || 1
    return (scale: number, x: number, y: number) => {
      const clamp = (position: number, excess: number) => {
        const limit = Math.max(0, excess / 2)
        return Math.max(-limit, Math.min(limit, position))
      }
      return {
        scale,
        x: clamp(x, Math.min(width, height * ratio) * scale - width),
        y: clamp(y, Math.min(height, width / ratio) * scale - height)
      }
    }
  }

  function zoom(factor: number, pointer?: { clientX: number; clientY: number }) {
    const rect = viewport.current!.getBoundingClientRect()
    const x = pointer ? pointer.clientX - rect.left - rect.width / 2 : 0
    const y = pointer ? pointer.clientY - rect.top - rect.height / 2 : 0
    const constrain = bounds()
    setView((previous) => {
      const scale = Math.min(8, Math.max(1, previous.scale * factor))
      const ratio = scale / previous.scale
      return constrain(scale, x + (previous.x - x) * ratio, y + (previous.y - y) * ratio)
    })
  }

  return (
    // ui-check-ignore raw-button: the picture is a zoom target and a draggable viewport
    <button
      ref={viewport}
      type="button"
      aria-label={`${alt}, ${Math.round(view.scale * 100)}% zoom`}
      aria-description="Click to zoom or fit. Drag to pan. Use Control and scroll, + or − to zoom, and 0 to fit."
      className="surface-inset block w-full min-w-0 touch-none overflow-hidden focus-ring-inset select-none"
      style={{ cursor: view.scale === 1 ? 'zoom-in' : 'grab' }}
      onClick={(event) => {
        if (event.detail && drag.current?.moved) return
        if (view.scale > 1) setView(fit)
        else zoom(2, event.detail ? event : undefined)
      }}
      onKeyDown={(event) => {
        if (event.ctrlKey || event.metaKey || event.altKey) return
        if (event.key === '0') setView(fit)
        else if (event.key === '+' || event.key === '=') zoom(1.5)
        else if (event.key === '-') zoom(1 / 1.5)
        else return
        event.preventDefault()
      }}
      onPointerDown={(event) => {
        drag.current = undefined
        if (event.button !== 0 || view.scale === 1) return
        event.currentTarget.setPointerCapture(event.pointerId)
        drag.current = { start: { x: event.clientX - view.x, y: event.clientY - view.y }, moved: false }
      }}
      onPointerMove={(event) => {
        const node = event.currentTarget
        const gesture = drag.current
        if (!gesture || !node.hasPointerCapture(event.pointerId)) return
        const x = event.clientX - gesture.start.x
        const y = event.clientY - gesture.start.y
        if (!gesture.moved && Math.hypot(x - view.x, y - view.y) < 4) return
        gesture.moved = true
        setView(bounds()(view.scale, x, y))
      }}
    >
      <img
        src={src}
        alt={alt}
        draggable={false}
        className="block h-auto max-h-[calc(100dvh-10rem)] w-full object-contain"
        style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.scale})` }}
      />
    </button>
  )
}
