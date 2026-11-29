/**
 * Why a message cannot be sent right now, as the controller derives it from engine state. Screens
 * map it to the composer's own reason type, which owns the wording.
 */
export type SendBlock =
  | { kind: 'connecting' }
  | { kind: 'history-unavailable' }
  /** A write was refused: saved history stays readable, but nothing new is saved until restart. */
  | { kind: 'saving-stopped' }
  | { kind: 'switching' }
  | { kind: 'updating-target' }
  | { kind: 'sending' }
  | { kind: 'loading-session' }
  /** The open Session is archived: its history reads, and sending waits for a restore. */
  | { kind: 'archived' }
  | { kind: 'turn-working' }
  /** The latest Turn ended, but its provider is still cleaning up; the next message waits for it. */
  | { kind: 'turn-finishing' }
  | { kind: 'provider-updating'; provider: string }
  | { kind: 'no-target' }
  | { kind: 'setup-incomplete'; provider: string }
  | { kind: 'target-unchecked'; provider: string }
  /** A reason the engine words itself, such as a Session that cannot be continued. */
  | { kind: 'engine'; reason: string; continuable: boolean }
