import { useEffect, useRef, useState, type ReactNode } from 'react'
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import { IconButton } from '@/components/ui/icon-button'
import { XIcon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { usesAppFrame } from '@/lib/desktop-platform'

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
  const [showInfo, setShowInfo] = useState(false)
  const idle = useRef<number | undefined>(undefined)
  useEffect(() => () => window.clearTimeout(idle.current), [])

  function revealInfo(hold = false) {
    setShowInfo(true)
    window.clearTimeout(idle.current)
    if (!hold) idle.current = window.setTimeout(() => setShowInfo(false), 1800)
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <DialogContent
        showCloseButton={false}
        data-info={showInfo || undefined}
        className="dark group/viewer flex h-dvh max-w-none flex-col items-center justify-center overflow-hidden rounded-none border-0 bg-scrim p-8 text-foreground shadow-none sm:max-w-none"
        onClick={(event) => {
          if (event.target === event.currentTarget) onClose()
        }}
        onPointerMove={(event) => {
          if (!event.buttons)
            revealInfo(
              event.clientY < 64 ||
                (event.target instanceof Element && !!event.target.closest('[data-slot="dialog-header"]'))
            )
        }}
        onPointerLeave={() => {
          window.clearTimeout(idle.current)
          setShowInfo(false)
        }}
        onKeyDown={(event) => {
          event.stopPropagation()
          if (event.metaKey || event.altKey || event.ctrlKey) return
          if (event.key === 'Tab') {
            revealInfo()
            return
          }
          if (event.shiftKey) return
          if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
            event.preventDefault()
            revealInfo()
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
        <DialogClose asChild>
          <IconButton
            data-slot="dialog-close"
            label="Close"
            size="md"
            className={cn(
              'absolute top-3 right-3 z-10 rounded-full bg-scrim text-foreground',
              usesAppFrame && 'mr-window-controls'
            )}
          >
            <XIcon />
          </IconButton>
        </DialogClose>
      </DialogContent>
    </Dialog>
  )
}

type Point = { x: number; y: number }
const fit = { scale: 1, x: 0, y: 0 }

export function ZoomableImage({
  src,
  alt,
  title = alt,
  detail
}: {
  src: string
  alt: string
  title?: string
  detail: string
}) {
  const [aspect, setAspect] = useState<number>()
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
    // Keep a panned picture reachable when the window shrinks.
    const resize = new ResizeObserver(() => {
      const constrain = bounds(node)
      setView((view) => (view.scale === 1 ? view : constrain(view.scale, view.x, view.y)))
    })
    resize.observe(node)
    return () => {
      resize.disconnect()
      node.removeEventListener('wheel', wheel)
    }
  }, [])

  // The zoom target follows the fitted pixels, including on portrait images.
  function bounds(node = viewport.current!) {
    const { clientWidth: width, clientHeight: height } = node
    return (scale: number, x: number, y: number) => {
      const clamp = (position: number, size: number) => {
        const limit = (size * (scale - 1)) / 2
        return Math.max(-limit, Math.min(limit, position))
      }
      return { scale, x: clamp(x, width), y: clamp(y, height) }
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
    <>
      <DialogHeader
        className={cn(
          'pointer-events-none absolute inset-x-0 top-0 z-10 items-center gap-1 bg-linear-to-b from-background/95 via-background/90 to-transparent px-24 pt-3 pb-12 text-center transition-opacity motion-reduce:transition-none can-hover:opacity-0 can-hover:group-data-[info=true]/viewer:opacity-100 can-hover:group-has-[[data-slot=dialog-close]:focus-visible]/viewer:opacity-100',
          usesAppFrame && 'mx-window-controls'
        )}
      >
        <DialogTitle
          title={title}
          className="line-clamp-2 max-w-full wrap-anywhere group-data-[info=true]/viewer:pointer-events-auto"
        >
          {title}
        </DialogTitle>
        <DialogDescription
          title={detail}
          className="line-clamp-2 max-w-full wrap-anywhere text-xs text-muted-foreground tabular-nums group-data-[info=true]/viewer:pointer-events-auto"
        >
          {detail}
        </DialogDescription>
      </DialogHeader>
      {/* ui-check-ignore raw-button: the picture is a zoom target and a draggable viewport */}
      <button
        ref={viewport}
        type="button"
        aria-label={`${alt}, ${Math.round(view.scale * 100)}% zoom`}
        aria-description="Click to zoom or fit. Drag to pan. Use Control and scroll, + or − to zoom, and 0 to fit."
        className="block max-w-[calc(100dvw-4rem)] touch-none focus-ring select-none"
        style={{ cursor: view.scale === 1 ? 'zoom-in' : 'grab', width: aspect && `calc((100dvh - 6rem) * ${aspect})` }}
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
          className="block h-auto max-h-[calc(100dvh-6rem)] w-full object-contain"
          onLoad={({ currentTarget }) => {
            if (currentTarget.naturalWidth > 0 && currentTarget.naturalHeight > 0)
              setAspect(currentTarget.naturalWidth / currentTarget.naturalHeight)
          }}
          style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.scale})` }}
        />
      </button>
    </>
  )
}
