import { cn } from '@/lib/class-names'

/** The same number shows on both devices. Matching it is what proves neither was swapped on the way. */
export function ComparisonDigits({ digits, className }: { digits: string; className?: string }) {
  return (
    <p className={cn('px-4 py-3 text-center text-title tabular-nums select-text', className)}>
      <span className="sr-only">Number to compare: </span>
      <code data-slot="comparison-digits">
        {digits.slice(0, 4)} {digits.slice(4)}
      </code>
    </p>
  )
}
