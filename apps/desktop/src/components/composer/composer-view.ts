// View types for the composer. They describe what the controls show; the engine's
// contracts (model catalog, option descriptors, runtime modes) are mapped onto these later.

export type ComposerTurnState = 'idle' | 'working' | 'stopping'

/** The Git checkout (branch, detached HEAD or linked worktree) shown beside the project. */
export type ComposerCheckoutView = {
  label: string
  isWorktree: boolean
  detached: boolean
}

/**
 * How a message is sent: right away, queued as the next turn, or steered into the running one;
 * `save` stores the edit of a queued message.
 */
export type SendMode = 'send' | 'queue' | 'steer' | 'save'

export type RuntimeModeView = {
  id: string
  label: string
  description: string
  icon: 'ask' | 'edits' | 'auto' | 'full'
  /** The mode removes approvals; shown in the warning color. */
  warning?: boolean
}

export type EffortLevelView = {
  id: string
  label: string
}

export type ModelView = {
  id: string
  label: string
  description?: string
  /** The reasoning effort levels this model offers, lowest first. Absent when it has none. */
  effortLevels?: EffortLevelView[]
  /** The model offers a fast mode. */
  fastMode?: boolean
}

export type EffortView = {
  valueId: string
  /** The level Reset returns to. */
  defaultId: string
  disabledReason?: string
}

export type FastModeView = {
  enabled: boolean
  disabledReason?: string
}

export type SessionOptionView =
  | {
      kind: 'select'
      id: string
      label: string
      values: { id: string; label: string }[]
      valueId: string
      /** Why it cannot be changed now, e.g. "Set when the session starts." */
      disabledReason?: string
    }
  | {
      kind: 'boolean'
      id: string
      label: string
      value: boolean
      disabledReason?: string
    }

export type ContextUsageView = { usedLabel: string; estimated?: boolean } & (
  { windowLabel: string; fraction: number } | { windowLabel?: never; fraction?: never }
)

export type AttachmentView = {
  id: string
  kind: 'image' | 'file'
  name: string
  previewUrl?: string
  status: 'ready' | 'pending' | 'unavailable'
}

export type QueuedMessageView = {
  /** False: this message offers no Steer (a task follow-up starts its own Turn). */
  canSteer?: boolean
  /** Why Steer cannot act on this message now; the control stays, disabled, and says so. */
  steerUnavailable?: string
  /** Why Delete cannot act on this message now, such as a Steer of it still being submitted. */
  deleteUnavailable?: string
  /** False: the message cannot be edited (a task follow-up). */
  canEdit?: boolean
  /** A quiet line under the message, such as why Enter queued it instead of steering. */
  note?: string
  id: string
  text: string
  attachments?: AttachmentView[]
  /** The immutable choices captured when this message was accepted. */
  settingsLabel?: string
  /** A problem with this message, e.g. "Could not be sent. It stays queued." */
  caption?: string
}

/** One entry of the composer's `/` menu (orca-screens.md, answer 14). */
export type SlashItemView = {
  id: string
  /** A provider skill (P18) or one of ByteBite Code's own commands. */
  kind: 'skill' | 'command'
  /** What the user types, with the slash: "/code-review". */
  token: string
  label: string
  description?: string
  /** Where a skill comes from, e.g. "Project" or "User". */
  scope?: string
}

export type SlashMenuView = {
  items: SlashItemView[]
  /** The provider's skill list is still loading. */
  loadingSkills?: boolean
}

/** A skill chosen from the `/` menu. It rides at the start of the next message. */
export type SkillPillView = { id: string; label: string }

/** Why a started session's model and options cannot change (they are fixed at its start). */
export const sessionOptionsFixedReason = 'Set when the session starts.'
