// View types for the pending GEN-250 background task designs (not approved). They describe what a
// row, a notice or the composer's strip shows, after the runtime spec's background task
// (docs/specs/provider-runtime-lifetime.md, Entities); the engine's records are mapped onto these.

export type BackgroundTaskEndView =
  { reason: 'exited'; exitCode?: number } | { reason: 'stopped' | 'closed' | 'lost' | 'unknown' }

export type BackgroundTaskView = {
  id: string
  kind: 'command' | 'agent' | 'other'
  /** The provider's label: a command line's title ("npm run dev") or an agent's name ("reviewer agent"). */
  label: string
  /** The full command, shown when the row opens. */
  command?: string
  state: 'running' | 'stopping' | 'ended'
  /** Stopping: no confirmation arrived within the spec's 5 seconds. */
  stopUnconfirmed?: boolean
  end?: BackgroundTaskEndView
  /** Running: time since it started, ticking ("3m 12s"). Ended: how long it ran. */
  elapsedLabel: string
  /** The most recent output; `droppedLabel` says how much came before it. */
  outputTail?: string
  droppedLabel?: string
}
