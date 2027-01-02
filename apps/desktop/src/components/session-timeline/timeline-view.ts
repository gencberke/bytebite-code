// View types for the session timeline composites. They describe what an Item shows,
// not engine state: the generated contracts are mapped onto these later.

export type UserMessageView = {
  text: string
  /** Formatted time ("3:53 PM"). */
  timeLabel: string
  /** `uncertain`: steering guidance the provider may or may not have received. */
  delivery: 'sending' | 'sent' | 'failed' | 'uncertain'
  /** Why a message was not delivered or its delivery is uncertain, when the provider said. */
  deliveryNote?: string
  /** The Skills the message ran, by name, from the slash menu (GEN-75). */
  skills?: string[]
}

/** Guidance the user sent into a running Turn, shown as their message inside that Turn's work. */
export type SteerMessageView = {
  text: string
  /** The Skills the guidance carried (GEN-75). */
  skills?: string[]
  timeLabel: string
  status: 'submitting' | 'applied' | 'rejected' | 'uncertain'
  reason?: string
}

export type AssistantMessageView = {
  text: string
  timeLabel: string
}

export type ReasoningView = {
  text: string
  /** The Thinking disclosure label. */
  label: string
}

export type ToolCallKind = 'command' | 'read' | 'list' | 'search' | 'edit' | 'create' | 'web' | 'mcp' | 'other'

export type ToolCallView = {
  id: string
  kind: ToolCallKind
  /** Past or present tense verb shown faint before the target: "Ran", "Read", "Tried to list". */
  verb: string
  target: string
  /** The provider's own one-line description of the call; shown in place of the verb and target. */
  intent?: string
  /** The explicit path that opens when the reader activates the display target. */
  path?: string
  status: 'running' | 'succeeded' | 'failed' | 'interrupted' | 'declined' | 'unknown'
  exitCode?: number
  durationLabel?: string
  /** Full command, shown when the line opens. */
  command?: string
  input?: string
  output?: string
}

export type ToolRunView = {
  /** One sentence over the whole run: "Listed 1 folder, ran 1 command, read 1 file". */
  summary: string
  calls: ToolCallView[]
  live: boolean
}

export type TurnBarView = {
  status: 'working' | 'stopping' | 'completed' | 'interrupted' | 'failed'
  limited?: boolean
  /** A preformatted duration, such as "12s" or "1m 2s". */
  durationLabel?: string
  /** Timestamp-based duration. A Turn without a recorded end can show a live elapsed time. */
  duration?: { startedAtMs: number; settledAtMs: number | null }
  /** Shown after the turn settles. */
  model?: string
  tokensLabel?: string
  /** What the tokens were, shown when the reader points at the count. */
  tokensBreakdown?: readonly { label: string; value: string }[]
  /**
   * `creatingWorktree`: a working Turn that waits for its new worktree before the agent starts
   * (GEN-74). The other two head the work an open Turn did before its agent waited for its
   * subagents: while it waits, and once it went on below.
   */
  phase?: 'creatingWorktree' | 'waitingForSubagents' | 'beforeWait'
}

/** An open Turn split at its agent's latest wait for its subagents. Live only: it ends as one Turn. */
export type TurnSplitView = {
  before: TurnBarView
  /** The line of the work since the wait; absent while the agent waits. */
  current?: TurnBarView
}

export type DiffLineView = {
  kind: 'context' | 'added' | 'removed'
  /** Line number in the new file; absent for removed lines. */
  newNumber?: number
  /** Line number in the old file; absent for added lines. */
  oldNumber?: number
  text: string
}

/** A run of adjacent lines. Lines between hunks are not shown. */
export type DiffHunkView = DiffLineView[]

export type FileChangeView = {
  path: string
  /** Set when the file was renamed. */
  previousPath?: string
  change: 'added' | 'modified' | 'deleted' | 'renamed'
  additions: number
  deletions: number
  hunks: DiffHunkView[]
  /** A provider supplied a body that could not be projected into line changes. */
  diffUnavailable?: boolean
  /** Only part of the patch is shown. */
  truncated?: boolean
}

/** A Work card keeps its loaded source and summary while its diff is folded. */
export type DeferredFileChangeView = Omit<FileChangeView, 'hunks'> & {
  hasPatch: boolean
  readHunks(): DiffHunkView[]
}

export type TaskStatus = 'pending' | 'in-progress' | 'done'

/** The agent's own task list for the turn (a todo list), as the provider reports it. */
export type TaskListView = {
  tasks: { id: string; text: string; status: TaskStatus }[]
}

/** A plan document the agent wrote, for example at the end of plan mode. Markdown. */
export type PlanView = {
  text: string
}

export type NoticeTone = 'warning' | 'error'

/** A notice that needs reading or acting on: a provider error, an interrupted turn. */
export type TonedNoticeView = {
  tone: NoticeTone
  title: string
  body?: string
  /** Raw provider output, behind "Details". */
  details?: string
}
