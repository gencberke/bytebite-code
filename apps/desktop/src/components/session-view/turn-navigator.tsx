import { useCallback, useEffect, useRef, useState, type WheelEventHandler } from 'react'
import { Button } from '@/components/ui/button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { cn } from '@/lib/class-names'

export type TurnPreview = { position: number; id: string; prompt: string; reply: string }
export type TurnNavigatorView = {
  last: number
  entries: TurnPreview[]
  read?(position: number, signal: AbortSignal): Promise<TurnPreview | undefined>
  jump(position: number, id?: string, progress?: number): void
}

const turnLabel = (position: number) => `Turn ${position + 1}`

/** Only the marks wait for a pause. Paging and the reading anchor follow every scroll. */
export function useReadingTurn() {
  const [reading, setReading] = useState<number>()
  const pending = useRef<number | undefined>(undefined)
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const commit = useCallback(() => {
    clearTimeout(timer.current)
    timer.current = undefined
    setReading(pending.current)
  }, [])
  useEffect(() => () => clearTimeout(timer.current), [])
  const track = useCallback(
    (position: number | undefined, source: 'scroll' | 'layout' | 'jump') => {
      pending.current = position
      if (source === 'scroll') {
        clearTimeout(timer.current)
        timer.current = setTimeout(commit, 140)
      } else if (source === 'jump' || !timer.current) commit()
    },
    [commit]
  )
  return { reading, track }
}

export function TurnNavigator({
  view,
  current,
  onWheel
}: {
  view: TurnNavigatorView
  current: number
  onWheel?: WheelEventHandler<HTMLDivElement>
}) {
  const [preview, setPreview] = useState<number>()
  const [remote, setRemote] = useState<TurnPreview>()
  const [error, setError] = useState<number>()
  const first = Math.max(0, Math.min(current - 4, view.last - 8))
  const positions = Array.from({ length: Math.min(9, view.last + 1) }, (_, i) => first + i)
  const missing =
    preview !== undefined && positions.includes(preview) && !view.entries.some((turn) => turn.position === preview)
  const read = view.read
  useEffect(() => {
    if (!missing || preview === undefined || !read) return
    const controller = new AbortController()
    setError(undefined)
    void read(preview, controller.signal)
      .catch(() => undefined)
      .then((turn) => {
        if (controller.signal.aborted) return
        if (turn) setRemote(turn)
        else setError(preview)
      })
    return () => controller.abort()
  }, [preview, missing, read])
  return (
    <div
      role="group"
      aria-label="Conversation turns"
      data-slot="turn-navigator"
      onWheel={onWheel}
      className="absolute turn-navigator-position top-1/2 z-10 flex -translate-y-1/2 flex-col"
    >
      {positions.map((index) => {
        const entry =
          view.entries.find((turn) => turn.position === index) ?? (remote?.position === index ? remote : undefined)
        const prompt = entry?.prompt ?? turnLabel(index)
        const reply = entry?.reply ?? (error === index ? 'Could not load this turn.' : 'Loading…')
        const active = current === index
        return (
          <Tooltip
            key={index}
            delayDuration={80}
            open={preview === index}
            onOpenChange={(open) => setPreview((old) => (open ? index : old === index ? undefined : old))}
          >
            <TooltipTrigger asChild>
              <Button
                variant="ghost"
                size="2xs"
                className="group h-4 w-10 hover:bg-transparent"
                aria-label={entry ? `${turnLabel(index)}: ${prompt}` : turnLabel(index)}
                aria-current={active ? 'location' : undefined}
                onClick={() => view.jump(index, entry?.id)}
              >
                <span
                  className={cn(
                    'h-0.5 rounded-full',
                    active
                      ? 'w-4 bg-foreground'
                      : 'w-3 bg-foreground/30 group-hover:bg-foreground/60 group-focus-visible:bg-foreground/60'
                  )}
                />
              </Button>
            </TooltipTrigger>
            <TooltipContent
              side="right"
              sideOffset={4}
              className="w-80 rounded-lg bg-popover p-3 text-row text-wrap text-popover-foreground"
            >
              <p className="line-clamp-2 font-medium">{prompt}</p>
              <p className="mt-1 line-clamp-3 text-muted-foreground">{reply}</p>
            </TooltipContent>
          </Tooltip>
        )
      })}
    </div>
  )
}
