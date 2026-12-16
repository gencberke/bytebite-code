import { useEffect, useState } from 'react'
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

const widths = ['scale-x-100', 'scale-x-75', 'scale-x-50', 'scale-x-35']
const turnLabel = (position: number) => `Turn ${position + 1}`

export function TurnNavigator({ view, current }: { view: TurnNavigatorView; current: number }) {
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
      className="absolute left-2 top-1/2 z-10 flex -translate-y-1/2 flex-col"
    >
      {positions.map((index) => {
        const entry =
          view.entries.find((turn) => turn.position === index) ?? (remote?.position === index ? remote : undefined)
        const prompt = entry?.prompt ?? turnLabel(index)
        const reply = entry?.reply ?? (error === index ? 'Could not load this turn.' : 'Loading…')
        const active = current === index
        const distance = Math.abs(index - (preview ?? current))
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
                className="h-2.5 w-11 justify-start hover:bg-transparent"
                aria-label={entry ? `${turnLabel(index)}: ${prompt}` : turnLabel(index)}
                aria-current={active ? 'location' : undefined}
                onClick={() => view.jump(index, entry?.id)}
              >
                <span
                  className={cn(
                    'h-0.5 w-7 origin-left rounded-full motion-safe:transition-transform',
                    widths[distance] ?? 'scale-x-25',
                    preview === index || (active && preview === undefined)
                      ? 'bg-foreground'
                      : active
                        ? 'bg-foreground/50'
                        : 'bg-foreground/25'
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
