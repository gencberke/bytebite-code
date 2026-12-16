import { useRef, type PointerEvent, type RefObject } from 'react'
import type { TurnNavigatorView } from './turn-navigator'

const unit = (value: number) => Math.min(1, Math.max(0, value))

/** The viewport covers fractions of ordered Turns. Its position must not depend on
 * the number or height of evicted rows. Measure only rows already inspected for residency. */
export function historyProgress(count: number, first: number, end: number) {
  const remaining = Math.max(0, count - end)
  return first + remaining > 0 ? unit(first / (first + remaining)) : 1
}

function paint(track: HTMLElement, ratio: number) {
  const thumb = track.firstElementChild as HTMLElement
  thumb.style.top = `${ratio * 100}%`
  thumb.style.transform = `translateY(-${ratio * 100}%)`
  track.setAttribute('aria-valuenow', String(Math.round(100 * ratio)))
}

export function updateHistoryScrollbar(track: HTMLElement, progress: number, overflow: boolean) {
  track.hidden = !overflow
  track.dataset.progress = String(progress)
  if (!track.hasAttribute('data-dragging')) paint(track, progress)
}

/** A bounded, indexed seek. Dragging previews the position and makes one read on release. */
export function HistoryScrollbar({
  track,
  scrollId,
  view,
  latest
}: {
  track: RefObject<HTMLDivElement | null>
  scrollId: string
  view: TurnNavigatorView
  latest(): void
}) {
  const drag = useRef<{ pointer: number; offset: number; start: number } | undefined>(undefined)
  const count = view.last + 1
  const seek = (ratio: number) => {
    if (ratio === 1) return latest()
    const position = Math.floor(ratio * count)
    view.jump(position, view.entries.find((row) => row.position === position)?.id, ratio)
  }
  const move = (event: PointerEvent<HTMLDivElement>) => {
    const held = drag.current
    if (!held || held.pointer !== event.pointerId) return
    const node = event.currentTarget
    const travel = node.clientHeight - node.firstElementChild!.clientHeight
    const ratio = unit((event.clientY - node.getBoundingClientRect().top - held.offset) / Math.max(1, travel))
    paint(node, ratio)
    return ratio
  }
  const cancel = () => {
    if (!drag.current) return
    drag.current = undefined
    const node = track.current
    if (!node) return
    node.removeAttribute('data-dragging')
    paint(node, Number(node.dataset.progress ?? 1))
  }
  return (
    <div
      ref={track}
      data-slot="history-scrollbar"
      role="scrollbar"
      aria-label="Conversation position"
      aria-controls={scrollId}
      aria-orientation="vertical"
      aria-valuenow={100}
      tabIndex={0}
      className="absolute inset-y-1 right-0 z-10 w-3 touch-none select-none opacity-50 hover:opacity-100 focus-visible:opacity-100 data-dragging:opacity-100"
      onWheel={(event) => {
        const scroll = document.getElementById(scrollId)
        if (scroll) scroll.scrollTop += event.deltaY
      }}
      onPointerDown={(event) => {
        if (event.button !== 0 || !event.isPrimary) return
        const node = event.currentTarget
        const box = node.firstElementChild!.getBoundingClientRect()
        const onThumb = event.clientY >= box.top && event.clientY <= box.bottom
        drag.current = {
          pointer: event.pointerId,
          offset: onThumb ? event.clientY - box.top : box.height / 2,
          start: onThumb ? event.clientY : -1
        }
        node.setPointerCapture(event.pointerId)
        node.setAttribute('data-dragging', '')
        move(event)
      }}
      onPointerMove={move}
      onPointerUp={(event) => {
        const ratio = move(event)
        if (ratio === undefined) return
        const changed = drag.current?.start !== event.clientY
        if (!changed) return cancel()
        // Leave the thumb at the requested position until the destination settles.
        drag.current = undefined
        event.currentTarget.removeAttribute('data-dragging')
        seek(ratio)
      }}
      onLostPointerCapture={cancel}
      onKeyDown={(event) => {
        if (event.key === 'Escape') return cancel()
        const scroll = document.getElementById(scrollId)
        if (!scroll) return
        const delta: Record<string, number> = {
          ArrowUp: -40,
          ArrowDown: 40,
          PageUp: -scroll.clientHeight,
          PageDown: scroll.clientHeight
        }
        if (event.key === 'Home') seek(0)
        else if (event.key === 'End') latest()
        else if (Object.hasOwn(delta, event.key)) scroll.scrollTop += delta[event.key]!
        else return
        event.preventDefault()
      }}
    >
      <div
        data-slot="history-thumb"
        className="absolute inset-x-0.5 min-h-control-sm rounded-full bg-chat-foreground-faint"
        style={{ height: `${100 / count}%` }}
      />
    </div>
  )
}
