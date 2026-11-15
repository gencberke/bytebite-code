import { Slider } from '@/components/ui/slider'
import { cn } from '@/lib/class-names'
import type { EffortLevelView } from './composer-view'

type EffortSliderProps = {
  levels: EffortLevelView[]
  valueId: string
  onValueChange: (id: string) => void
  disabled?: boolean
}

/**
 * A stepped slider: one dot per level, the levels up to the current one filled.
 * The thumb is a 32 px control; Radix keeps it inside the track, so the dots sit inset by half of it.
 */
export function EffortSlider({ levels, valueId, onValueChange, disabled }: EffortSliderProps) {
  const index = Math.max(
    levels.findIndex((level) => level.id === valueId),
    0
  )
  const last = levels.length - 1
  const current = levels[index]

  return (
    <Slider
      min={0}
      max={last}
      step={1}
      value={[index]}
      disabled={disabled}
      onValueChange={([next]) => {
        const level = next === undefined ? undefined : levels[next]
        if (level) onValueChange(level.id)
      }}
      className="h-control-md"
      trackClassName="data-[orientation=horizontal]:h-control-md bg-secondary"
      thumbProps={{
        'aria-label': 'Effort',
        'aria-valuetext': current?.label,
        // The popover-colored ring cuts the thumb out of the track; the focus outline lands on it.
        className: 'size-control-md border-0 bg-primary ring-4 ring-popover'
      }}
      trackChildren={
        <span aria-hidden="true" className="pointer-events-none absolute inset-y-0 right-4 left-4">
          {levels.map((level, position) =>
            position === index ? null : (
              <span
                key={level.id}
                style={{ left: `${last === 0 ? 0 : (position / last) * 100}%` }}
                className={cn(
                  'absolute top-1/2 size-1.5 -translate-1/2 rounded-full',
                  position < index ? 'bg-primary-foreground/50' : 'bg-muted-foreground/60'
                )}
              />
            )
          )}
        </span>
      }
    />
  )
}
