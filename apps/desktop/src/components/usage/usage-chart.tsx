import { cn } from '@/lib/class-names'
import type { UsageBucketView, UsageMetric, UsageProviderSummaryView } from './usage-page-view'
import { bucketLabel, formatMetric, formatTokens, formatUsdTick } from './usage-wording'

/** Series inks by provider position: the first provider takes the text color, the next a lighter step. */
const fillClass = ['fill-chart-1/20', 'fill-chart-3/25', 'fill-chart-2/20', 'fill-chart-4/30']
const strokeClass = ['stroke-chart-1', 'stroke-chart-3', 'stroke-chart-2', 'stroke-chart-4']
export const dotClass = ['bg-chart-1', 'bg-chart-3', 'bg-chart-2', 'bg-chart-4']

const WIDTH = 600
const HEIGHT = 160
const TICKS = 3

/** A round step that splits `peak` into about `count` parts, and the axis maximum it gives. */
function niceScale(peak: number, count: number) {
  if (peak <= 0) return { max: 0, ticks: [0] }
  const rough = peak / count
  const magnitude = 10 ** Math.floor(Math.log10(rough))
  const step = ([1, 2, 2.5, 5, 10].find((factor) => factor * magnitude >= rough) ?? 10) * magnitude
  const max = Math.ceil(peak / step - 1e-9) * step
  const ticks: number[] = []
  for (let value = 0; value <= max + step * 1e-6; value += step) ticks.push(value)
  return { max, ticks }
}

/**
 * One stacked area per provider over the period's buckets, after T3 Code's provider chart. Plain
 * SVG: the plot stretches to the width, and the axis labels are text laid over it, so they keep
 * the interface size at any width.
 */
export function UsageChart({
  title,
  metric,
  providers,
  buckets,
  bucketSize
}: {
  title: string
  metric: UsageMetric
  providers: UsageProviderSummaryView[]
  buckets: UsageBucketView[]
  bucketSize: 'hour' | 'day'
}) {
  const series = providers.map((entry, index) => ({
    name: entry.provider.name,
    values: buckets.map((bucket) => (metric === 'cost' ? bucket.costByProvider[index] : bucket.tokensByProvider[index]))
  }))
  const totals = buckets.map((bucket) => (metric === 'cost' ? bucket.costUsd : bucket.tokens))
  const scale = niceScale(Math.max(0, ...totals), TICKS)
  const x = (column: number) => (buckets.length > 1 ? (column / (buckets.length - 1)) * WIDTH : WIDTH / 2)
  const y = (value: number) => (scale.max > 0 ? HEIGHT - (value / scale.max) * HEIGHT : HEIGHT)
  const tick = (value: number) => (metric === 'cost' ? formatUsdTick(value, scale.max) : formatTokens(value))

  // Each band lies between the providers below it and itself.
  let below = buckets.map(() => 0)
  const bands = series.flatMap(({ name, values }, index) => {
    const base = below
    below = base.map((value, column) => value + (values[column] ?? 0))
    // Unknown costs break both the fill and the stroke. Keep real zero endpoints, but avoid
    // tracing an empty band along the priced provider underneath it.
    const runs: number[][] = []
    values.forEach((value, column) => {
      if (value === undefined) return
      const previous = values[column - 1]
      if (previous === undefined || (metric === 'cost' && previous === 0 && value === 0)) runs.push([])
      runs.at(-1)!.push(column)
    })
    return runs
      .filter((run) => run.length > 1 || values[run[0]!] !== 0)
      .map((run) => {
        const first = run[0]!
        const top = run.map((column) => `${x(column)},${y(below[column]!)}`)
        const bottom = run.map((column) => `${x(column)},${y(base[column]!)}`).reverse()
        return {
          key: `${name}-${first}`,
          index,
          point: run.length === 1 ? { cx: x(first), cy: y(below[first]!) } : undefined,
          area: `M${top.join('L')}L${bottom.join('L')}Z`,
          line: `M${top.join('L')}`
        }
      })
  })

  const peak = buckets.reduce<{ value: number; startMs: number } | undefined>((best, bucket, column) => {
    const value = totals[column] ?? 0
    return value > (best?.value ?? 0) ? { value, startMs: bucket.startMs } : best
  }, undefined)
  const summary = peak
    ? `${title}: highest ${formatMetric(metric, peak.value)} on ${bucketLabel(peak.startMs, bucketSize)}`
    : title
  const last = buckets.length - 1
  const labelled = buckets.flatMap((bucket, column) =>
    column === 0 || column === last || (buckets.length > 2 && column === Math.floor(last / 2))
      ? [{ column, startMs: bucket.startMs }]
      : []
  )

  return (
    <div className="flex min-w-0 gap-2">
      <div className="flex min-w-0 flex-1 flex-col gap-2">
        <svg
          role="img"
          aria-label={summary}
          viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
          preserveAspectRatio="none"
          className="block h-40 w-full overflow-visible"
        >
          {scale.ticks.map((value) => (
            <line
              key={value}
              x1={0}
              x2={WIDTH}
              y1={y(value)}
              y2={y(value)}
              className="stroke-border"
              vectorEffect="non-scaling-stroke"
            />
          ))}
          {bands.map(({ key, index, point, area, line }) => {
            const stroke = strokeClass[index % strokeClass.length]
            if (point) return <circle key={key} {...point} r={1} strokeWidth={2} className={stroke} fill="none" />
            return (
              <g key={key}>
                <path d={area} className={fillClass[index % fillClass.length]} />
                <path
                  d={line}
                  fill="none"
                  strokeWidth={1.5}
                  strokeLinejoin="round"
                  className={stroke}
                  vectorEffect="non-scaling-stroke"
                />
              </g>
            )
          })}
        </svg>
        <div aria-hidden="true" className="relative h-4 text-xs text-muted-foreground">
          {labelled.map(({ column, startMs }, index) => (
            <span
              key={column}
              className={cn(
                'absolute top-0 leading-none whitespace-nowrap',
                index === 0 ? 'left-0' : index === labelled.length - 1 ? 'right-0' : '-translate-x-1/2'
              )}
              style={
                index === 0 || index === labelled.length - 1 ? undefined : { left: `${(x(column) / WIDTH) * 100}%` }
              }
            >
              {bucketLabel(startMs, bucketSize)}
            </span>
          ))}
        </div>
      </div>
      <div aria-hidden="true" className="relative h-40 w-12 shrink-0 text-xs text-muted-foreground tabular-nums">
        {scale.ticks.map((value) => (
          <span
            key={value}
            className="absolute right-0 -translate-y-1/2 leading-none"
            style={{ top: `${(y(value) / HEIGHT) * 100}%` }}
          >
            {tick(value)}
          </span>
        ))}
      </div>
    </div>
  )
}
