import { useRef, type KeyboardEvent, type PointerEvent } from 'react'
import { cn } from '@/lib/class-names'

type PanelResizeHandleProps = {
  /** The panel edge the handle sits on. Dragging away from the panel widens it. */
  edge: 'left' | 'right'
  label: string
  width: number
  min: number
  max: number
  onWidthChange: (width: number) => void
}

const KEY_STEP = 16

/**
 * A panel's inner edge: an 8 px hit area with a 1 px line on hover, focus and while dragging.
 * Dragging or the arrow keys change the width within its bounds.
 */
export function PanelResizeHandle({ edge, label, width, min, max, onWidthChange }: PanelResizeHandleProps) {
  const direction = edge === 'right' ? 1 : -1
  const drag = useRef<{ startX: number; startWidth: number } | null>(null)
  const clamp = (value: number) => Math.min(Math.max(value, min), max)

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    event.currentTarget.setPointerCapture(event.pointerId)
    drag.current = { startX: event.clientX, startWidth: width }
  }
  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    if (!drag.current) return
    onWidthChange(clamp(drag.current.startWidth + direction * (event.clientX - drag.current.startX)))
  }
  const onPointerUp = () => {
    drag.current = null
  }
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === 'ArrowLeft') onWidthChange(clamp(width - direction * KEY_STEP))
    else if (event.key === 'ArrowRight') onWidthChange(clamp(width + direction * KEY_STEP))
    else return
    event.preventDefault()
  }

  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuenow={width}
      aria-valuemin={min}
      aria-valuemax={max}
      tabIndex={0}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerUp}
      onKeyDown={onKeyDown}
      className={cn(
        // ui-check-ignore bare-outline-none: the line itself turns the focus color
        'group absolute inset-y-0 z-10 w-2 cursor-col-resize outline-none',
        edge === 'right' ? '-right-1' : '-left-1'
      )}
    >
      {/* The line sits exactly on the panel's own border, so the edge appears to light up. */}
      <span
        className={cn(
          'absolute inset-y-0 w-px bg-transparent transition-colors group-hover:bg-ring/50 group-focus-visible:bg-ring group-active:bg-ring',
          edge === 'right' ? 'right-1' : 'left-1'
        )}
      />
    </div>
  )
}
