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
  /** The Skills captured with this message (GEN-75). */
  skills?: SkillPillView[]
  /** The immutable choices captured when this message was accepted. */
  settingsLabel?: string
  /** A problem with this message, e.g. "Could not be sent. It stays queued." */
  caption?: string
}

/** One entry of the composer's `/` menu: a provider's own command or Skill (GEN-75). */
export type SlashItemView = {
  id: string
  kind: 'skill' | 'command'
  /** What the user types, with the slash: "/code-review". */
  token: string
  label: string
  description?: string
  /** Where it comes from, e.g. "Project", "User" or a plugin's name. */
  scope?: string
  /** What follows the name, e.g. "<instructions>"; the highlighted row's hint shows in the footer. */
  hint?: string
}

/**
 * Design variants still waiting for the owner (GEN-75). Absent, the menu shows the recommended
 * one: two-line rows with the source on the right, Commands and Skills headings, one muted line
 * for a list that has no rows, and the highlighted row's hint in a footer.
 */
export type SlashMenuDesign = {
  /** `b`: one-line rows with a source badge. `c`: the hint as the second line, the source as an icon. */
  row?: 'b' | 'c'
  /** `b`: Skills grouped by source. `c`: one flat list. */
  sections?: 'b' | 'c'
  /** `b`: placeholder rows while loading. `c`: an "Updating" marker while the earlier list stays. */
  states?: 'b' | 'c'
}

export type SlashMenuView = {
  items: SlashItemView[]
  /** One muted line under the rows: why there are none yet, or that more are loading. */
  status?: string
  /** Offered as a row under `status` when reading the list again may help. */
  onRetry?: () => void
  /** The menu opened: the screen may refresh a stale list, once per opening, never per key. */
  onOpen?: () => void
  /** A design variant still waiting for the owner; fixtures only. */
  design?: SlashMenuDesign
}

/** A skill chosen from the `/` menu. It rides at the start of the next message. */
export type SkillPillView = { id: string; label: string }

/** Why a started session's model and options cannot change (they are fixed at its start). */
export const sessionOptionsFixedReason = 'Set when the session starts.'
