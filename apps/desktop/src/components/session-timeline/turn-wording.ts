// The words of a turn's own lines: the duration and usage on the Turn line, the line while it
// stops, and the reasoning row's title.

/** "42s", "2m 5s" from a minute on, and "1h 15m" from an hour on. */
export function turnDurationLabel(seconds: number) {
  const minutes = Math.floor(seconds / 60)
  if (minutes >= 60) return `${Math.floor(minutes / 60)}h ${minutes % 60}m`
  return minutes ? `${minutes}m ${seconds % 60}s` : `${seconds}s`
}

export type TurnUsageCounts = {
  /** Includes what was read from the cache. */
  inputTokens: number | null
  outputTokens: number | null
  cachedInputTokens?: number | null
  /** The provider reported every count of the turn. */
  complete: boolean
}

/** "285", "9.2k", "905k", "1.5M": a count to take in at a glance. */
function shortCount(count: number) {
  if (count < 1000) return String(count)
  const [value, unit] = count < 999_500 ? [count / 1000, 'k'] : [count / 1_000_000, 'M']
  return `${value < 9.95 ? Number(value.toFixed(1)) : Math.round(value)}${unit}`
}

/**
 * The exact counts behind the short label. Every request of a turn reads the conversation again,
 * mostly from the cache, so cached input stands apart from the input that was new.
 */
export function turnUsageBreakdown(usage: TurnUsageCounts | undefined) {
  if (!usage) return undefined
  const { inputTokens, outputTokens, cachedInputTokens } = usage
  const parts: { label: string; value: string }[] = []
  const add = (label: string, count: number) => parts.push({ label, value: count.toLocaleString('en-US') })
  if (inputTokens !== null && cachedInputTokens) {
    add('Read from cache', cachedInputTokens)
    add('New input', Math.max(0, inputTokens - cachedInputTokens))
  } else if (inputTokens !== null) add('Input', inputTokens)
  if (outputTokens !== null) add('Output', outputTokens)
  return parts.length ? parts : undefined
}

/** The turn's token use as reported; a partial report says so. */
export function turnUsageLabel(usage: TurnUsageCounts | undefined) {
  if (!usage) return 'Usage not reported'
  const { inputTokens, outputTokens } = usage
  if (inputTokens !== null && outputTokens !== null) {
    const label = `${shortCount(inputTokens + outputTokens)} tokens`
    return usage.complete ? label : `${label} reported (partial)`
  }
  if (inputTokens !== null) return `${shortCount(inputTokens)} input tokens (partial)`
  if (outputTokens !== null) return `${shortCount(outputTokens)} output tokens (partial)`
  return 'Usage not reported'
}

/** The activity line while a turn stops. */
export const turnStoppingLabel = 'Stopping…'

/** The title of a reasoning row. */
export const reasoningLabel = 'Thinking'
