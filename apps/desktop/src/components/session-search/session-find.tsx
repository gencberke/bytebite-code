import { useLayoutEffect, useRef } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { ArrowRotateCwIcon, ChevronDownMdIcon, ChevronUpMdIcon, XIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'

export type FindView =
  { kind: 'idle' | 'searching' | 'error' | 'missing' } | { kind: 'ready'; current: number; total: number }

export function SessionFind({
  query,
  focusRequest,
  view,
  onQueryChange,
  onMove,
  onClose
}: {
  query: string
  focusRequest?: number
  view: FindView
  onQueryChange(value: string): void
  onMove(offset: number): void
  onClose(): void
}) {
  const input = useRef<HTMLInputElement>(null)
  useLayoutEffect(() => {
    input.current?.focus({ preventScroll: true })
    input.current?.select()
  }, [focusRequest])
  const move = (offset: number) => {
    input.current?.focus({ preventScroll: true })
    onMove(offset)
  }
  const failed = view.kind === 'error' || view.kind === 'missing'
  const canMove = view.kind === 'ready' && view.total > 0
  const label =
    view.kind === 'ready'
      ? view.total
        ? `${view.current} of ${view.total}`
        : 'No matches'
      : view.kind === 'error'
        ? 'Search failed'
        : view.kind === 'missing'
          ? 'Match unavailable'
          : view.kind === 'searching'
            ? 'Searching…'
            : ''
  return (
    <div
      role="search"
      aria-label="Find in session"
      data-slot="session-find"
      className="flex shrink-0 justify-end px-3 pt-2"
    >
      <div className="flex w-full max-w-sm items-center gap-1">
        <Input
          ref={input}
          aria-label="Find in session"
          placeholder="Find in session"
          value={query}
          className="h-control-sm flex-1 px-2"
          onChange={(event) => onQueryChange(Array.from(event.currentTarget.value).slice(0, 200).join(''))}
          onKeyDown={(event) => {
            if (event.nativeEvent.isComposing || event.key !== 'Enter') return
            event.preventDefault()
            if (failed) onMove(0)
            else if (canMove) onMove(event.shiftKey ? -1 : 1)
          }}
        />
        <span role="status" aria-atomic="true" className="shrink-0 px-1 text-xs text-muted-foreground tabular-nums">
          {label}
        </span>
        {failed ? (
          <IconButton label="Retry search" onClick={() => move(0)}>
            <ArrowRotateCwIcon />
          </IconButton>
        ) : (
          <>
            <IconButton label="Previous match" disabled={!canMove} onClick={() => move(-1)}>
              <ChevronUpMdIcon />
            </IconButton>
            <IconButton label="Next match" disabled={!canMove} onClick={() => move(1)}>
              <ChevronDownMdIcon />
            </IconButton>
          </>
        )}
        <IconButton label="Close find" onClick={onClose}>
          <XIcon />
        </IconButton>
      </div>
    </div>
  )
}
