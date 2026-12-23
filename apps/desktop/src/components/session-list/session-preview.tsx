import { useEffect, useRef, useState, type ReactElement } from 'react'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { ActivityTime } from './session-activity-time'
import { sessionStateLabel } from './session-list-view'
import type { SessionPreviewView, TurnExcerpt } from './session-preview-view'
import { SessionStateIcon } from './session-state-icon'

/** One bounded read after hover intent or keyboard focus. A closed row never retains the Turn. */
export function SessionPreview({ view, children }: { view: SessionPreviewView; children: ReactElement }) {
  const trigger = useRef<HTMLButtonElement>(null)
  const [open, setOpen] = useState(!!view.defaultOpen)
  const [side, setSide] = useState<'right' | 'bottom'>('right')
  const [excerpt, setExcerpt] = useState<TurnExcerpt>()
  const { id, state, read, turnStartedAtMs } = view
  useEffect(() => {
    if (!open) return
    const request = new AbortController()
    void read(id, request.signal).then(
      (turn) => {
        if (!request.signal.aborted) setExcerpt(turn)
      },
      () => {
        if (!request.signal.aborted) setExcerpt(undefined)
      }
    )
    return () => {
      request.abort()
    }
  }, [open, id, state, read, turnStartedAtMs])

  return (
    <Tooltip
      open={open}
      onOpenChange={(next) => {
        if (next && trigger.current?.closest('[data-dragging-tab]')) return
        if (next && trigger.current) {
          const room = window.innerWidth - trigger.current.getBoundingClientRect().right
          setSide(room < 200 ? 'bottom' : 'right')
        } else setExcerpt(undefined)
        setOpen(next)
      }}
    >
      <TooltipTrigger
        asChild
        ref={trigger}
        onFocus={(event) => {
          if (event.target !== event.currentTarget) event.preventDefault()
        }}
        onPointerMove={(event) => {
          if (event.buttons || (event.target as Element).closest('button,input')) event.preventDefault()
        }}
      >
        {children}
      </TooltipTrigger>
      <TooltipContent
        side={side}
        align="start"
        sideOffset={12}
        collisionPadding={8}
        onEscapeKeyDown={(event) => event.stopPropagation()}
        className="surface-floating w-80 max-w-(--radix-tooltip-content-available-width) max-h-(--radix-tooltip-content-available-height) overflow-hidden bg-popover p-3 text-left text-wrap text-popover-foreground"
      >
        <PreviewBody view={view} excerpt={excerpt} />
      </TooltipContent>
    </Tooltip>
  )
}

function PreviewBody({ view, excerpt }: { view: SessionPreviewView; excerpt?: TurnExcerpt }) {
  return (
    <div className="flex flex-col gap-2 text-row wrap-anywhere" data-slot="session-preview">
      <div className="flex items-center gap-1.5 text-xs text-muted-foreground">
        <span aria-hidden>
          <SessionStateIcon state={view.state} />
        </span>
        <span>{sessionStateLabel[view.state]}</span>
        <span className="min-w-0 flex-1 truncate">{excerpt?.model || view.model}</span>
        <span className="tabular-nums">
          <ActivityTime timestamp={view.lastActivityAtMs} />
        </span>
      </div>
      {excerpt?.prompt && <p className="line-clamp-2 text-muted-foreground">{excerpt.prompt}</p>}
      {excerpt?.reply && <p className="line-clamp-3">{excerpt.reply}</p>}
    </div>
  )
}
