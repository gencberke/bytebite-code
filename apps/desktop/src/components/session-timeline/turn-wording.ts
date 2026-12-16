// The words of a turn's own lines: the duration and usage on the Turn line, the line while it
// stops, and the reasoning row's title.

/** "42s", or "2m 5s" from a minute on. */
export function turnDurationLabel(seconds: number) {
  const minutes = Math.floor(seconds / 60)
  return minutes ? `${minutes}m ${seconds % 60}s` : `${seconds}s`
}

export type TurnUsageCounts = {
  inputTokens: number | null
  outputTokens: number | null
  /** The provider reported every count of the turn. */
  complete: boolean
}

/** The turn's token use as reported; a partial report says so. */
export function turnUsageLabel(usage: TurnUsageCounts | undefined) {
  if (!usage) return 'Usage not reported'
  const { inputTokens, outputTokens } = usage
  if (inputTokens !== null && outputTokens !== null) {
    const label = `${(inputTokens + outputTokens).toLocaleString('en-US')} tokens`
    return usage.complete ? label : `${label} reported (partial)`
  }
  if (inputTokens !== null) return `${inputTokens.toLocaleString('en-US')} input tokens (partial)`
  if (outputTokens !== null) return `${outputTokens.toLocaleString('en-US')} output tokens (partial)`
  return 'Usage not reported'
}

/** The activity line while a turn stops. */
export const turnStoppingLabel = 'Stopping…'

/** The title of a reasoning row. */
export const reasoningLabel = 'Thinking'

export const turnProgressSteps = {
  start: 'Start work',
  input: 'Request input',
  respond: 'Finish turn',
  command: 'Run commands',
  read: 'Read files',
  list: 'Inspect folders',
  search: 'Search the workspace',
  edit: 'Edit files',
  create: 'Create files',
  web: 'Search the web',
  mcp: 'Use connected tools',
  tool: 'Use tools'
}

export function observedStepLabel(label: string, count: number) {
  return count > 1 ? `${label} · ${count}` : label
}
