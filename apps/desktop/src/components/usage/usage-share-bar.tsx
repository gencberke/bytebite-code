import type { UsageTypeSplit } from './usage-page-view'
import { formatPercent, typeLabels } from './usage-wording'

// Each kind of token keeps one ink on every chart: output strongest, cache reads faintest.
const order: (keyof UsageTypeSplit)[] = ['input', 'cacheRead', 'cacheWrite', 'output']
const ink: Record<keyof UsageTypeSplit, string> = {
  input: 'bg-chart-3',
  cacheRead: 'bg-chart-4',
  cacheWrite: 'bg-chart-2',
  output: 'bg-chart-1'
}

/** A segmented bar of the period's tokens or cost by kind, with a legend of the amounts. */
export function UsageShareBar({
  title,
  split,
  format
}: {
  title: string
  split: UsageTypeSplit
  format: (value: number) => string
}) {
  const segments = order.filter((key) => split[key] > 0).map((key) => ({ key, value: split[key] }))
  const total = segments.reduce((sum, segment) => sum + segment.value, 0)
  if (total <= 0) return null
  return (
    <section aria-label={title} className="flex min-w-0 flex-col gap-3">
      <h3 className="text-row font-medium text-foreground">{title}</h3>
      <div
        role="img"
        aria-label={`${title}: ${segments.map((segment) => `${typeLabels[segment.key]} ${format(segment.value)}`).join(', ')}`}
        className="flex h-2 gap-0.5"
      >
        {segments.map((segment) => (
          <div
            key={segment.key}
            title={`${typeLabels[segment.key]} · ${format(segment.value)} · ${formatPercent(segment.value / total)}`}
            className={`h-full min-w-1 rounded-xs ${ink[segment.key]}`}
            // Grow by share, never by the raw amount: grow factors summing under 1 leave the bar part-filled.
            style={{ flex: `${segment.value / total} 1 0` }}
          />
        ))}
      </div>
      <div className="flex flex-wrap gap-x-4 gap-y-1 text-xs">
        {segments.map((segment) => (
          <span key={segment.key} className="flex items-center gap-1.5">
            <span aria-hidden="true" className={`size-2 rounded-xs ${ink[segment.key]}`} />
            <span className="text-muted-foreground">{typeLabels[segment.key]}</span>
            <span className="text-foreground tabular-nums">{format(segment.value)}</span>
          </span>
        ))}
      </div>
    </section>
  )
}
