// Why the composer cannot send right now, and how it says so. Screens map engine state onto
// these reasons; the wording stays with the composer.

export type ComposerBlock =
  | { kind: 'connecting' }
  | { kind: 'history-unavailable' }
  /** A write was refused: saved history stays readable, but nothing new is saved until restart. */
  | { kind: 'saving-stopped' }
  | { kind: 'switching' }
  | { kind: 'updating-target' }
  /** The work settings of the next turn are being applied. */
  | { kind: 'updating-settings' }
  | { kind: 'sending' }
  | { kind: 'loading-session' }
  /** The session is archived; restoring it is the way on. */
  | { kind: 'archived' }
  | { kind: 'turn-working' }
  /** The latest turn ended and its agent is still shutting down. */
  | { kind: 'turn-finishing' }
  | { kind: 'provider-updating'; provider: string }
  | { kind: 'no-target' }
  | { kind: 'setup-incomplete'; provider: string }
  | { kind: 'target-unchecked'; provider: string }
  /** A reason the engine words itself, such as a Session that cannot be continued. */
  | { kind: 'engine'; reason: string; continuable: boolean }

export function composerBlockText(block: ComposerBlock): string {
  switch (block.kind) {
    case 'connecting':
      return 'Connecting to the engine…'
    case 'history-unavailable':
      return 'History is unavailable'
    case 'saving-stopped':
      return 'Saving stopped. Restart ByteBite Code to send'
    case 'switching':
      return 'Switching session…'
    case 'updating-target':
      return 'Updating workspace…'
    case 'updating-settings':
      return 'Updating work settings…'
    case 'sending':
      return 'Sending…'
    case 'loading-session':
      return 'Loading session…'
    case 'archived':
      return 'This session is archived. Restore it before sending.'
    case 'turn-working':
      return 'Wait for this turn to finish, or stop it'
    case 'turn-finishing':
      return 'Cleaning up after the last turn…'
    case 'provider-updating':
      return `${block.provider} is updating`
    case 'no-target':
      return 'Choose a project or folder to start'
    case 'setup-incomplete':
      return `Complete ${block.provider} setup before sending`
    case 'target-unchecked':
      return `Check ${block.provider} for the selected folder before sending`
    case 'engine':
      return block.reason
  }
}

/**
 * Whether typing is pointless while blocked. Only permanent storage or non-continuable
 * session faults lock the editor; transient target/provider states keep drafting open
 * and only disable Send.
 */
export function composerReadOnly(block: ComposerBlock | undefined) {
  return (
    block !== undefined &&
    (block.kind === 'history-unavailable' ||
      block.kind === 'saving-stopped' ||
      block.kind === 'archived' ||
      (block.kind === 'engine' && !block.continuable))
  )
}

/** A short wait the composer shows as progress in its send slot rather than as a disabled Send. */
export function composerWaiting(block: ComposerBlock | undefined) {
  return block?.kind === 'sending' || block?.kind === 'turn-finishing'
}

/** The session is archived: Restore is the way on. */
export function restoreBeforeSending(block: ComposerBlock | undefined) {
  return block?.kind === 'archived'
}

/** Why an archived session's mode and model cannot change (session-archive.md). */
export const archivedChangeReason = 'This session is archived. Restore it first.'

/** The engine's reason this Session can take no more messages; a new session is the way on. */
export function cannotContinue(block: ComposerBlock | undefined) {
  return block?.kind === 'engine' && !block.continuable
}
