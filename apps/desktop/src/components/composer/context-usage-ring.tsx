import { cn } from '@/lib/class-names'

const RADIUS = 6
const CIRCUMFERENCE = 2 * Math.PI * RADIUS

/** The ring itself: how full the window is, in the text color around it. */
export function ContextRingMark({ fraction, className }: { fraction: number; className?: string }) {
  return (
    <svg viewBox="0 0 16 16" className={cn('size-4 -rotate-90', className)} aria-hidden="true">
      {/* The track is the ring's own color at a quarter strength, in SVG rather than as an opacity step. */}
      <circle cx="8" cy="8" r={RADIUS} fill="none" strokeWidth="2" strokeOpacity={0.25} className="stroke-current" />
      <circle
        cx="8"
        cy="8"
        r={RADIUS}
        fill="none"
        strokeWidth="2"
        strokeLinecap="round"
        strokeDasharray={CIRCUMFERENCE}
        strokeDashoffset={CIRCUMFERENCE * (1 - fraction)}
        className="stroke-current"
      />
    </svg>
  )
}
