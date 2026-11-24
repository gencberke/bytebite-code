// Pending design (GEN-250, D-62): the side panel's Background tasks tab. States and end
// reasons follow the provider runtime lifetime spec (docs/specs/provider-runtime-lifetime.md).

export type BackgroundTaskEnd =
  | { reason: 'exited'; code?: number }
  | { reason: 'stopped' }
  | { reason: 'closed' }
  | { reason: 'lost' }
  | { reason: 'unknown' }

export type BackgroundTaskOutputView =
  /** The bounded tail, oldest first; `dropped` says how much earlier output was let go. */
  | { kind: 'tail'; text: string; dropped?: string }
  /** The provider reports output only at the end, or has reported none yet. */
  | { kind: 'none'; note: string }

export type BackgroundTaskView = {
  id: string
  /** The command, or the agent's name. */
  label: string
  kind: 'command' | 'agent'
  /** "4m 12s": how long it ran, or has run so far. */
  elapsed: string
  /** `stop-unconfirmed`: still stopping after 5 seconds without the provider's confirmation. */
  state: 'running' | 'stopping' | 'stop-unconfirmed' | 'ended'
  end?: BackgroundTaskEnd
  /** "3 min ago", for an ended task. */
  ended?: string
  output?: BackgroundTaskOutputView
  expanded?: boolean
}
