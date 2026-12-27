import { SideChats } from './side-chats.ts'
import type { ReadingPosition } from '../lib/reading-position'
import { attachmentTargetKey } from '../app-source/attachment-source.ts'
import { ComposerFlow, type ComposerSendMode } from './composer-flow.ts'
import { hasSentReviewComments, readSentText, userMessageOf } from './sent-message.ts'
import { BranchFlow } from './branch-flow.ts'
import { WorktreeFlow } from './worktree-flow.ts'
import { ArchiveChoice } from './archive-choice.ts'
import { lastProject, lastUsedModel, rememberProject, projectModel, type ProjectModel } from './project-preferences.ts'
import { ArchiveUndo } from './archive-undo.ts'
import type {
  ApprovalRequest,
  Command,
  DraftState,
  KeepAwakeMode,
  Project,
  RestartContinuation,
  SessionControl,
  SessionSummary,
  Snapshot,
  StorageState,
  HistoryTextValue,
  HistoryWindow,
  TurnOverview,
  WorkspaceCheckout,
  WorkspaceChoice
} from '../generated/contracts'
import { listedSessions } from './listed-sessions.ts'
import { readRelative } from './session-relative.ts'
import { SessionHistoryState } from './session-history-state.ts'
import { ChildRequestControls } from './child-request-controls.ts'
import { DelegatedChildHistories } from './delegated-child-histories.ts'
import { HistoryCacheBudget, HistoryReadPool } from './history-cache-budget.ts'
import type { PlatformSource } from '../app-source/platform-source'
import { UnconfirmedCommand, type SessionConnection, type SessionSource } from '../app-source/session-source.ts'
import type { SendBlock } from './send-block'
import type { ConversationState, QuestionAnswer, QuestionRequest } from '../app-source/conversation-source'
import { isConfiguring } from '../app-source/work-control-source.ts'
import type { SessionWorkControl, WorkControlState, WorkOptions } from '../app-source/work-control-source'
import { ViewStore } from './view-store.ts'
import type { CommandReceipt } from '../generated/contracts'
import type { EditorOrigin, EditorTarget } from '../app-source/editor-source'
import type { AttachmentTarget } from '../app-source/attachment-source'

export type QuestionDraft = { step: number; answers: QuestionAnswer[] }

export type SessionControllerState = {
  dashboard?: boolean
  snapshot?: Snapshot
  control?: SessionControl
  timeline?: SessionHistoryState
  historyRead?: { pending: boolean; error?: string }
  selected?: string
  draftProjectId: string | null
  workspaceDraft: { value: string; checked: boolean }
  selectionPending: boolean
  configurePending: boolean
  /** An app-wide error: the connection, a refused selection or a reset reading position. */
  error?: string
  /** Errors of failed actions, keyed like composer drafts; each shows only with the Session or draft it ran for. */
  actionErrors: Record<string, string>
  conversation?: ConversationState
  workControl?: WorkControlState
  questionDrafts: Record<string, QuestionDraft>
}

/**
 * How long a Stop the engine has not yet reflected keeps Stop showing progress. A missed or late
 * Turn update then offers Stop again instead of leaving it waiting.
 */
const STOP_ACKNOWLEDGE_MS = 5000

/** What the sidebar and the tab strip list. */
export type SidebarView = {
  canManage?: boolean
  canOperate?: boolean
  sessions: SessionSummary[]
  projects: Project[]
  /**
   * When this run saw each listed Session read: its unread mark cleared, as opening it does. A read
   * Done or Failed keeps its sidebar mark for a while after (GEN-290). Forgotten when it is unread
   * again or no longer listed.
   */
  readAtMs: Readonly<Record<string, number>>
}

/** What the app frame reads: the selection, the snapshot-wide state and the draft's target. */
export type FrameView = {
  dashboard?: boolean
  selected?: string
  selectionPending: boolean
  connected: boolean
  setup?: DraftState | null
  storage?: StorageState | null
  runtimeRecoveryError?: string | null
  draftProjectId: string | null
  workspaceDraft: { value: string; checked: boolean }
  /** The ids of the existing Sessions, in snapshot order. */
  sessionIds: string[]
}

/** The selected Session's live record: what its timeline and docks read. */
export type SelectedSessionView = {
  selected?: string
  selectionPending: boolean
  control?: SessionControl
  timeline?: SessionHistoryState
  /** Counts the history view's changes, so its readers render each one. */
  timelineRevision: number
  /** Counts the user's sends in this Session; each returns its view to the latest Turn. */
  latestRequest: number
  historyRead?: { pending: boolean; error?: string }
  conversation?: ConversationState
  /** The selected Session's work control. */
  work?: SessionWorkControl
  questionDrafts: Record<string, QuestionDraft>
  /** The composer or action error of the target in view, else the app-wide error. */
  error?: string
  block?: SendBlock
  restartContinuation?: RestartContinuation
  /**
   * Saving stopped and the Session's runtime is gone: its latest Turn no longer works, though
   * its saved status could not be updated (GEN-154).
   */
  workEndedUnsaved: boolean
  /** The pending approvals of the Session's delegated children, which its dock shows (GEN-69). */
  childApprovals: ChildApproval[]
}

/** A delegated child's pending approval as its parent shows it: the child's own Request (GEN-69). */
export type ChildApproval = { sessionId: string; request: ApprovalRequest }

/** What the composer reads besides its own drafts and attachments. */
export type ComposerView = {
  selected?: string
  session?: SessionSummary
  checkout?: WorkspaceCheckout
  turn?: TurnOverview
  work?: SessionWorkControl
  workDraft?: WorkControlState['draft']
  workDraftCatalog?: WorkControlState['draftCatalog']
  draftModels?: WorkControlState['draftModels']
  configuring: boolean
  /** Stop was clicked for this Turn and the engine has not reported it yet: Stop shows progress. */
  stopRequested: boolean
  context?: ConversationState['progress'][string]['context']
  block?: SendBlock
}

type SelectionRequest = { id?: string; fromArchive: boolean }

/** A read error is a plain object with a message, not an Error. */
function readFailure(error: unknown) {
  return typeof error === 'object' && error !== null && 'message' in error ? String(error.message) : String(error)
}

const sessionTarget = (id: string): AttachmentTarget => ({ kind: 'session', id })

function missingSession(error: unknown, sessionId: string) {
  return (
    typeof error === 'object' &&
    error !== null &&
    'code' in error &&
    error.code === 'sessionNotFound' &&
    'sessionId' in error &&
    error.sessionId === sessionId
  )
}

/** A typed missing-entity read error for this Session's requested entity. */
function missingEntity(error: unknown, sessionId: string, entityId: string) {
  return (
    typeof error === 'object' &&
    error !== null &&
    'code' in error &&
    error.code === 'entityNotFound' &&
    'sessionId' in error &&
    error.sessionId === sessionId &&
    'entityId' in error &&
    error.entityId === entityId
  )
}

/**
 * Application-lifetime ordering and drafts over the Session source. It is the one owner of
 * selection, configure and history ordering; the narrow views below are what it publishes, so
 * each part of the screen subscribes only to what it reads.
 */
export class SessionController {
  readonly sideChats: SideChats
  private readonly side: boolean
  readonly composer: ComposerFlow
  /** The composer's branch picker and New session's pending branch. */
  private readonly sessionBranches: BranchFlow
  private readonly owner?: SessionController
  private stopDraft?: () => void
  get branches(): BranchFlow {
    return this.owner && !this.state.selected ? this.owner.sessionBranches : this.sessionBranches
  }
  readonly worktrees: WorktreeFlow
  /** The choice Archive offers while a Session's delegated tasks run (GEN-69). */
  readonly archiveChoice = new ArchiveChoice(() => this.source.sessionArchive)
  /** The one-step Undo after the user archives a Session. */
  readonly archiveUndo: ArchiveUndo
  /** What the user folded or opened in conversations, kept for the app run (GEN-319). */
  readonly timelineFolds: Map<string, boolean>
  readonly sidebar = new ViewStore<SidebarView>({ sessions: [], projects: [], readAtMs: {} })
  readonly frame = new ViewStore<FrameView>({
    selectionPending: true,
    connected: false,
    draftProjectId: null,
    workspaceDraft: { value: '', checked: true },
    sessionIds: []
  })
  readonly selectedSession = new ViewStore<SelectedSessionView>({
    selectionPending: true,
    timelineRevision: 0,
    latestRequest: 0,
    questionDrafts: {},
    workEndedUnsaved: false,
    childApprovals: []
  })
  readonly composerView = new ViewStore<ComposerView>({ configuring: false, stopRequested: false })
  private state: SessionControllerState = {
    draftProjectId: null,
    workspaceDraft: { value: '', checked: true },
    selectionPending: true,
    configurePending: false,
    actionErrors: {},
    questionDrafts: {}
  }
  private closed = false
  private listeners = new Set<() => void>()
  private selectionQueue: Promise<void> = Promise.resolve()
  private selectionGeneration = 0
  private configureQueue: Promise<void> = Promise.resolve()
  private configureGeneration = 0
  /** An accepted archive opening, kept until another selection succeeds or the Session leaves. */
  private archivedSelection?: string
  private desiredProjectId: string | null = null
  /** The Project's model the New session draft last started with; a pick made since then is the user's. */
  private draftModel?: ProjectModel
  // The visible desktop launch can choose once. Later host rows must not
  // replace the template the user has reviewed.
  private remoteDraft?: { id?: string; projectId: string | null }
  private pendingSelections = new Set<SelectionRequest>()
  private knownProjects = new Set<string>()
  private sessionIds: string[] = []
  private selectedSummaryIndex = -1
  private readonly stopRequests = new Map<string, { turnId: string; timer: ReturnType<typeof setTimeout> }>()
  /** Continue and queued-message steering in flight, per Session. */
  private readonly pendingWork = new Set<string>()
  /** The Session of each question draft, so deletion can discard drafts of unselected Sessions. */
  private questionDraftSessions = new Map<string, string>()
  private stopConversation?: () => void
  private stopWorkControl?: () => void
  private stopProviders?: () => void
  private stopComposer?: () => void
  private timelineRevision = 0
  private currentHistory?: SessionHistoryState
  /** The open Session's delegated children that wait on a Request (GEN-69). */
  private readonly childRequests: ChildRequestControls
  private childRequestsQueued = false
  private historyAnchor?: string
  private latestRequest = 0
  private historyItemAnchor?: string
  private historyEntryAnchor?: string
  private awaitingHistorySnapshot = false
  private draftCheck?: AbortController
  private historyResyncs = 0
  private retainedHistoryBudget = new HistoryCacheBudget()
  get historyBudget() {
    return this.retainedHistoryBudget
  }
  readonly historyReads: HistoryReadPool
  readonly readingPositions: Map<string, ReadingPosition>
  /** A window can route a selection to an already open tab in another pane. */
  paneNavigation?: {
    manageExtensions?(harness: string, folder: string, query: string, noMatch: boolean): void
    redirect(id?: string): SessionController | undefined
    focus(): Promise<boolean>
    begin(): () => boolean
    active(): SessionController
    generation(): number
    received(id: string): void
    selected(): void
    leaving(id: string): void
  }
  /**
   * What the delegated children's histories retain, apart from the open Session's: a child read in
   * the Subagents tab never pushes the parent's timeline past its limit, and the parent's history
   * opening again never leaves a child counted against a budget it replaced (sixth outside review).
   */
  private readonly childHistoryBudget = new HistoryCacheBudget()
  /** The delegated children's own histories, read in the Subagents tab (GEN-69). */
  readonly childHistories = new DelegatedChildHistories((sessionId, failed) => {
    // A gap's snapshot is stale: its epoch reads nothing the replacing snapshot does not read again.
    const epoch = this.awaitingHistorySnapshot ? undefined : this.state.snapshot?.epoch
    if (!epoch || this.closed) return undefined
    return new SessionHistoryState(
      this.source.historyReader,
      epoch,
      sessionId,
      this.childHistoryBudget,
      this.historyReads,
      () => {},
      () => {},
      failed
    )
  })
  readonly connection: SessionConnection
  readonly source: SessionSource
  readonly platform: PlatformSource

  constructor(source: SessionSource, platform: PlatformSource, owner?: SessionController, side = false) {
    this.side = side
    this.sideChats = owner?.sideChats ?? new SideChats(source)
    this.owner = owner
    this.archiveUndo = owner?.archiveUndo ?? new ArchiveUndo()
    this.historyReads = owner?.historyReads ?? new HistoryReadPool()
    this.readingPositions = owner?.readingPositions ?? new Map()
    this.timelineFolds = owner?.timelineFolds ?? new Map()
    this.source = source
    this.platform = platform
    this.composer = new ComposerFlow(source, this.composerContext, owner?.composer)
    this.childRequests = new ChildRequestControls(source.historyReader, this.historyReads, () => {
      // Published after the change that caused it, never inside a publication.
      if (this.childRequestsQueued) return
      this.childRequestsQueued = true
      queueMicrotask(() => {
        this.childRequestsQueued = false
        this.publishChildRequests()
      })
    })
    this.worktrees = new WorktreeFlow(source.worktrees)
    this.sessionBranches = new BranchFlow(source.branches, (target, checkout) => {
      // The draft's checkout arrives with its next snapshot. Files and Changes of every
      // Session in the switched worktree follow the engine's `checkoutSwitched` event.
      if (target.kind === 'session' && this.currentHistory?.scope.sessionId === target.sessionId)
        this.currentHistory.control.adoptCheckout(checkout)
    })
    this.connection = source.connect({
      snapshot: (snapshot) => {
        if (!side) snapshot = this.sideChats.project(snapshot)
        const { sessions } = snapshot
        // Only a new list can change the identities that the frame tracks.
        if (this.archivedSelection && sessions.some((row) => row.id === this.archivedSelection))
          this.archivedSelection = undefined
        if (
          sessions !== this.state.snapshot?.sessions &&
          (sessions.length !== this.sessionIds.length ||
            sessions.some((row, index) => row.id !== this.sessionIds[index]))
        )
          this.sessionIds = sessions.map((row) => row.id)
        const initial = !this.state.snapshot
        const replaceHistory =
          this.awaitingHistorySnapshot ||
          (this.state.snapshot !== undefined && this.state.snapshot.epoch !== snapshot.epoch)
        if (replaceHistory) {
          // The snapshot can reveal a missed archive or deletion while a
          // selection waits for an earlier receipt. A new Session awaiting
          // its first summary was never in the old list and stays eligible.
          const previous = this.state.snapshot?.sessions
          for (const request of this.pendingSelections) {
            if (
              !request.fromArchive &&
              previous?.some((row) => row.id === request.id) &&
              !sessions.some((row) => row.id === request.id)
            )
              this.pendingSelections.delete(request)
          }
        }
        const current = new Set(snapshot.projects.map((project) => project.id))
        const removed =
          this.state.draftProjectId &&
          this.knownProjects.has(this.state.draftProjectId) &&
          !current.has(this.state.draftProjectId)
        if (removed) this.desiredProjectId = null
        this.knownProjects = current
        const previousDraft = this.state.snapshot?.draft
        if (!owner && previousDraft && previousDraft.workModeRevision !== snapshot.draft?.workModeRevision)
          this.branches.draftTargetChanged()
        // Skill pills belong to the instance and folder they were chosen for (GEN-75).
        if (!owner && snapshot.draft)
          this.composer.keepSkillsOf(
            { kind: 'draft', id: 'new' },
            snapshot.draft.providerInstance,
            snapshot.draft.launchWorkspace ?? snapshot.draft.workspace
          )
        this.update({
          snapshot,
          ...this.conversationUpdate(snapshot),
          workControl: this.source.workControl?.read(),
          ...(removed ? { draftProjectId: null } : {}),
          ...(this.source.prepareStart && snapshot.draft ? { draftProjectId: snapshot.draft.projectId } : {}),
          ...(!owner && snapshot.draft && this.state.workspaceDraft.checked
            ? { workspaceDraft: { value: snapshot.draft.workspace, checked: true } }
            : {})
        })
        if (
          !owner &&
          this.source.draftScope === undefined &&
          initial &&
          snapshot.draft &&
          !snapshot.draft.workspace &&
          !this.state.configurePending
        ) {
          const saved = lastProject(!!this.composer.readDraft())
          const project = snapshot.projects.find((p) => p.id === saved)
          if (project) void this.chooseTarget(project.root, project.id)
        }
        // A gap can hide the archive or deletion of the Session an archive choice was asked for.
        const choice = this.archiveChoice.read()
        if (choice && !snapshot.sessions.some((session) => session.id === choice.sessionId))
          this.archiveChoice.forget(choice.sessionId)
        if (replaceHistory) {
          // A Session selected during the renewal read its control before this
          // snapshot; retire that read like the one the gap interrupted.
          this.currentHistory?.disconnect()
          this.awaitingHistorySnapshot = false
          this.childHistories.reset()
        }
        if (!owner && (initial || replaceHistory)) {
          this.draftCheck?.abort()
          this.draftCheck = new AbortController()
          void this.reconcileSavedDrafts(snapshot, this.draftCheck.signal)
        }
        if (replaceHistory) {
          const selected = this.state.selected
          if (
            selected &&
            selected !== this.archivedSelection &&
            !snapshot.sessions.some((session) => session.id === selected)
          ) {
            this.leave(selected)
            void this.reconcileMissingSession(selected, snapshot.epoch)
          } else if (selected) this.openHistory(true)
        }
      },
      event: (event) => {
        const update = event.update
        this.childHistories.event(event.sequence, update)
        if (update.kind === 'sessionRemoved' || update.kind === 'sessionArchived')
          this.archiveChoice.forget(update.sessionId)
        if (update.kind === 'sessionRemoved' || update.kind === 'sessionChanged')
          this.archiveUndo.forget(update.kind === 'sessionChanged' ? update.session.id : update.sessionId)
        if (update.kind === 'sessionRemoved') {
          if (!owner) this.forgetSession(update.sessionId)
          this.leave(update.sessionId)
        } else if (update.kind === 'worktreeRemoval') {
          const { outcome } = update
          if (!outcome.removed)
            this.setError(`Could not remove ${outcome.name}.${outcome.message ? ` ${outcome.message}` : ''}`)
        } else {
          // An archive leaves the active list: the window leaves the Session as it would a deleted
          // one, but keeps its drafts for a restore. An archived Session opened to read stays open.
          if (update.kind === 'sessionArchived' && update.sessionId !== this.archivedSelection)
            this.leave(update.sessionId, true)
          this.childRequests.event(event.sequence, update)
          this.currentHistory?.event(event.sequence, update)
        }
      },
      watches: (ids) => this.childHistories.watches(ids),
      refresh: async (ids) => {
        const current = this.currentHistory
        if (this.closed || !current) return
        const id = current.scope.sessionId
        let result: Awaited<ReturnType<SessionHistoryState['refresh']>> = 'current'
        try {
          if (!ids || ids.has(id)) result = await current.refresh()
        } catch (error) {
          if (
            !this.closed &&
            current === this.currentHistory &&
            id === this.state.selected &&
            missingSession(error, id)
          ) {
            if (!this.owner) this.forgetSession(id)
            this.leave(id)
            return
          }
          throw error
        }
        if (result === 'closed' || this.closed || current !== this.currentHistory || id !== this.state.selected) return
        if (result === 'gap') this.openHistory(true)
        await Promise.all([this.childRequests.refresh(ids), this.childHistories.refresh(ids)])
      },
      resync: () => {
        this.cancelForkWaits()
        this.awaitingHistorySnapshot = true
        this.childRequests.clear()
        this.childHistories.reset()
        this.currentHistory?.disconnect()
        this.connection?.control?.(undefined)
        this.update({ control: undefined, ...this.conversationUpdate() })
      },
      error: (message) => {
        this.cancelForkWaits()
        this.setError(message)
      }
    })
    if (owner) {
      // New session has one target, one configuration queue and one pending branch in the window.
      const syncDraft = () => {
        const { draftProjectId, workspaceDraft, configurePending } = owner.read()
        if (
          draftProjectId !== this.state.draftProjectId ||
          workspaceDraft !== this.state.workspaceDraft ||
          configurePending !== this.state.configurePending
        )
          this.update({ draftProjectId, workspaceDraft, configurePending })
      }
      this.stopDraft = owner.subscribe(syncDraft)
      syncDraft()
    }
    this.stopConversation = source.conversation?.subscribe(() => {
      this.update(this.conversationUpdate())
    })
    this.stopWorkControl = source.workControl?.subscribe(() => {
      const workControl = source.workControl?.read()
      // A global snapshot already adopted its matching work state before this notification.
      if (workControl !== this.state.workControl) this.update({ workControl })
    })
    // The send block reads providers and the composer's sending state.
    this.stopProviders = source.providers?.subscribe(() => this.publish())
    this.stopComposer = this.composer.subscribeTarget(() => this.publish())
    this.publish()
    // A renderer start selects the draft; navigating/remounting a screen never reconnects.
    if (!owner) void this.select()
  }

  read = () => this.state
  /** Read-only acceptance diagnostics; the normal UI never depends on these values. */
  historyDiagnostics = () => ({
    ...this.historyBudget.usage(),
    pendingReads: this.historyReads.usage(),
    constructionSlots: this.historyBudget.construction.usage(),
    selected: this.state.selected,
    controlStatus: this.state.control?.latestTurn?.status,
    controlTurnId: this.state.control?.latestTurn?.id,
    readingAnchor: { turnId: this.historyAnchor, itemId: this.historyItemAnchor, entryId: this.historyEntryAnchor },
    frozen: !!this.state.timeline && this.state.timeline !== this.currentHistory,
    displayed: this.state.timeline?.diagnostics(),
    replacement: this.currentHistory !== this.state.timeline ? this.currentHistory?.diagnostics() : undefined
  })
  /** Find begins in the Item at the top of the viewport or its Turn's opening message. */
  readingItem() {
    const turn = this.historyAnchor ? this.state.timeline?.turns.entry(this.historyAnchor) : undefined
    return this.historyItemAnchor ?? turn?.userMessage?.id ?? turn?.finalAssistantMessage?.id
  }

  setHistoryAnchor = (id?: string, itemId?: string, entryId?: string) => {
    const changed =
      this.historyAnchor !== id || this.historyItemAnchor !== itemId || this.historyEntryAnchor !== entryId
    this.historyAnchor = id
    this.historyItemAnchor = itemId
    this.historyEntryAnchor = entryId
    if (
      changed &&
      !this.state.historyRead?.error &&
      this.currentHistory &&
      this.state.timeline &&
      this.state.timeline !== this.currentHistory
    ) {
      const pending = this.currentHistory
      queueMicrotask(() => {
        if (!this.closed && this.currentHistory === pending && this.state.timeline !== pending) this.openHistory(true)
      })
    }
  }
  private clearHistory() {
    const current = this.currentHistory
    this.currentHistory = undefined
    current?.close()
    if (this.state.timeline !== current) this.state.timeline?.close()
    this.historyAnchor = undefined
    this.historyItemAnchor = undefined
    this.historyEntryAnchor = undefined
    this.connection?.control?.(undefined)
    this.update({ control: undefined, timeline: undefined, historyRead: undefined, ...this.conversationUpdate() })
  }
  private openHistory(preserve = false) {
    const { selected, snapshot } = this.state
    if (!selected || !snapshot) {
      this.clearHistory()
      return
    }
    const previous = this.currentHistory
    const anchor = preserve
      ? { turnId: this.historyAnchor, itemId: this.historyItemAnchor, entryId: this.historyEntryAnchor }
      : undefined
    let preparingAnchor = true
    let anchorRecovery: Promise<boolean> | undefined
    const initialControl = preserve && previous?.scope.epoch === snapshot.epoch ? previous.control.read() : undefined
    this.currentHistory = undefined
    if (preserve) previous?.disconnect()
    else this.clearHistory()
    const frozen = this.state.timeline
    const receipt =
      anchor?.turnId && !anchor.itemId && anchor.entryId
        ? frozen?.receiptAnchor(anchor.turnId, anchor.entryId)
        : undefined
    // Stage one bounded successor while the old display still owns its rows.
    // Both generations share text construction and transport slots.
    const budget = frozen ? new HistoryCacheBudget(this.historyBudget.construction) : this.historyBudget
    if (previous && previous !== this.state.timeline) previous.close()
    const changed = () => {
      if (this.closed || this.currentHistory !== view) return
      this.timelineRevision++
      const control = view.control.read()
      if (
        control?.summary !== this.state.control?.summary ||
        control?.sequence !== this.state.control?.sequence ||
        control?.epoch !== this.state.control?.epoch ||
        control?.sessionId !== this.state.control?.sessionId
      )
        this.connection.control?.(control)
      if (!preparingAnchor && view.turns.loaded() && this.state.timeline !== view) {
        // Transfer exact ready immutable bodies after retiring the frozen owner.
        // Metadata is already current; mismatched revisions are never adopted.
        const old = this.state.timeline
        const candidates: { value: HistoryTextValue; sequence: number }[] = []
        for (const turn of view.turns.entries()) {
          const sequence = view.turns.sequenceFor(turn.id) ?? 0
          const opening = turn.userMessage ?? turn.openingNotice
          if (opening) candidates.push({ value: opening.text, sequence })
          if (turn.finalAssistantMessage) candidates.push({ value: turn.finalAssistantMessage.text, sequence })
        }
        if (anchor?.turnId && anchor.itemId) {
          const items = view.items(anchor.turnId, 'all')
          // The bounded anchor window may contain several open outputs. Transfer
          // every already-ready matching body without issuing more page reads.
          for (const item of items.entries()) {
            const sequence = items.sequenceFor(item.id) ?? 0
            candidates.push({ value: item.text, sequence })
            if (item.work) candidates.push({ value: item.work.output, sequence }, { value: item.work.title, sequence })
            if (item.id === anchor.itemId && item.work?.changeCount) {
              const files = view.changes(anchor.turnId, item.id)
              for (const file of files.entries()) {
                const sequence = files.sequenceFor(file.id) ?? 0
                candidates.push(
                  { value: file.path, sequence },
                  { value: file.change, sequence },
                  { value: file.diff, sequence }
                )
              }
            }
          }
        }
        const ready =
          old?.scope.epoch === view.scope.epoch && old.scope.sessionId === view.scope.sessionId
            ? candidates
                .filter(({ value }) => !value.complete)
                .map(({ value, sequence }) => ({ value, sequence, ready: old.ordinaryText.ready(value) }))
            : []
        old?.close()
        this.retainedHistoryBudget = budget
        const adopted = ready
          .filter(({ value, sequence, ready: body }) => body && view.ordinaryText.adoptReady(value, sequence, body))
          .map(({ value }) => value)
        // A published replacement ends the run of consecutive recoveries.
        this.historyResyncs = 0
        this.update({ timeline: view, control, historyRead: undefined, ...this.conversationUpdate() })
        // Mounting effects claim the still-open bodies as soon as the replacement
        // is published. A body nobody claimed (its Turn folded during the gap)
        // releases its charge instead of holding the shared budget.
        if (adopted.length)
          setTimeout(() => {
            for (const value of adopted) view.ordinaryText.releaseReady(value)
          })
      } else this.update({ control, ...this.conversationUpdate() })
    }
    const view = new SessionHistoryState(
      this.source.historyReader,
      snapshot.epoch,
      selected,
      budget,
      this.historyReads,
      changed,
      () => {},
      (error) => {
        if (this.closed || this.currentHistory !== view) return
        if (
          selected === this.archivedSelection &&
          selected === this.state.selected &&
          !this.awaitingHistorySnapshot &&
          this.state.snapshot?.epoch === snapshot.epoch &&
          missingSession(error, selected)
        ) {
          this.forgetSession(selected)
          this.leave(selected)
          return
        }
        if (preserve && this.historyAnchor && missingEntity(error, selected, this.historyAnchor)) {
          this.historyAnchor = undefined
          this.historyItemAnchor = undefined
          this.historyEntryAnchor = undefined
          if (anchor) {
            anchor.turnId = undefined
            anchor.itemId = undefined
            anchor.entryId = undefined
          }
          this.setError('The previous reading position is no longer available. Showing the latest history.')
          anchorRecovery = view.turns.request({ kind: 'latest' }).catch((reason) => {
            if (this.currentHistory === view)
              this.update({
                historyRead: { pending: false, error: reason instanceof Error ? reason.message : String(reason) }
              })
            return false
          })
          return
        }
        // The connection is already replacing an expected stream gap. It is
        // neither a failed user command nor a persistent historical read error.
        if (this.awaitingHistorySnapshot && view.refreshing()) return
        const message =
          error instanceof Error
            ? error.message
            : typeof error === 'object' && error !== null && 'message' in error
              ? String(error.message)
              : String(error)
        const recovering = view.refreshing() && !this.awaitingHistorySnapshot
        // An exhausted allowance leaves the frozen view with history Retry for this Session.
        if (preparingAnchor || (recovering && this.historyResyncs >= 2))
          this.update({ historyRead: { pending: false, error: message } })
        else this.setError(message)
        if (recovering && this.historyResyncs++ < 2)
          queueMicrotask(() => {
            if (this.currentHistory === view) this.openHistory(true)
          })
      },
      initialControl
    )
    this.currentHistory = view
    this.update({ control: initialControl, historyRead: { pending: true } })
    void (async () => {
      await view.open(anchor?.turnId ? { kind: 'around', anchorId: anchor.turnId } : { kind: 'latest' })
      if (anchorRecovery) await anchorRecovery
      if (this.currentHistory !== view) return
      if (!view.turns.loaded() || view.refreshing() || this.state.historyRead?.error) return
      try {
        if (receipt && anchor?.turnId && anchor.entryId) {
          const turnId = anchor.turnId
          const { requestId, questionId, selectionId } = receipt
          const requests = view.requests(turnId)
          const removed = () => {
            if (this.historyAnchor === turnId && this.historyEntryAnchor === anchor.entryId)
              this.historyEntryAnchor = undefined
            anchor.entryId = undefined
          }
          if (!(await this.readNestedAnchor(view, (window) => requests.request(window), requestId, 'first', removed)))
            return
          if (questionId && requests.entry(requestId) && anchor.entryId) {
            const questions = view.questions(turnId, requestId)
            if (
              !(await this.readNestedAnchor(view, (window) => questions.request(window), questionId, 'first', removed))
            )
              return
            if (selectionId && questions.entry(questionId) && anchor.entryId) {
              const selections = view.selections(turnId, requestId, questionId)
              if (
                !(await this.readNestedAnchor(
                  view,
                  (window) => selections.request(window),
                  selectionId,
                  'first',
                  removed
                ))
              )
                return
            }
          }
        }
        if (anchor?.turnId && anchor.itemId) {
          const turn = view.turns.entry(anchor.turnId)
          if (
            turn &&
            turn.userMessage?.id !== anchor.itemId &&
            turn.openingNotice?.id !== anchor.itemId &&
            turn.finalAssistantMessage?.id !== anchor.itemId
          ) {
            const items = view.items(turn.id, 'all')
            const active = turn.status === 'working' || turn.status === 'stopping'
            // A removed nested anchor falls back within its surviving parent,
            // where that collection opens by default, before the frozen view retires.
            if (
              !(await this.readNestedAnchor(
                view,
                (window) => items.request(window),
                anchor.itemId,
                active ? 'latest' : 'first',
                () => {
                  if (this.historyAnchor === anchor.turnId && this.historyItemAnchor === anchor.itemId) {
                    this.historyItemAnchor = undefined
                    this.historyEntryAnchor = undefined
                  }
                  anchor.itemId = undefined
                  anchor.entryId = undefined
                }
              ))
            )
              return
            const item = anchor.itemId ? items.entry(anchor.itemId) : undefined
            const files = item?.work?.changeCount ? view.changes(turn.id, item.id) : undefined
            if (
              item &&
              files &&
              !(await this.readNestedAnchor(
                view,
                (window) => files.request(window),
                anchor.entryId,
                'first',
                () => {
                  if (this.historyItemAnchor === item.id && this.historyEntryAnchor === anchor.entryId)
                    this.historyEntryAnchor = undefined
                  anchor.entryId = undefined
                }
              ))
            )
              return
          }
        }
      } catch (error) {
        if (this.currentHistory === view)
          this.update({
            historyRead: {
              pending: false,
              error:
                error instanceof Error
                  ? error.message
                  : typeof error === 'object' && error !== null && 'message' in error
                    ? String(error.message)
                    : String(error)
            }
          })
        return
      }
      if (this.currentHistory === view && !view.refreshing()) {
        preparingAnchor = false
        changed()
      }
    })()
  }
  /** Reads around a nested anchor; a typed missing anchor of this Session reads its parent's default window instead. */
  private async readNestedAnchor(
    view: SessionHistoryState,
    request: (window: HistoryWindow) => Promise<boolean>,
    anchorId: string | undefined,
    fallback: 'first' | 'latest',
    removed: () => void
  ) {
    if (!anchorId) return request({ kind: fallback })
    try {
      return await request({ kind: 'around', anchorId })
    } catch (error) {
      if (this.currentHistory !== view || !missingEntity(error, view.scope.sessionId, anchorId)) throw error
      removed()
      return request({ kind: fallback })
    }
  }
  reloadHistory = () => {
    this.historyResyncs = 0
    this.openHistory(true)
  }
  private conversationUpdate(snapshot = this.state.snapshot) {
    const conversation = this.source.conversation?.read()
    const entries = Object.entries(this.state.questionDrafts)
    if (!entries.length) return { conversation, questionDrafts: this.state.questionDrafts }
    const kept = entries.filter(([id]) => {
      const question = conversation?.questions.find((q) => q.id === id)
      if (question) return question.status === 'pending' || question.uncertain
      // Only the selected Session's questions are loaded. An unloaded or
      // settled Request keeps its draft until its Session is deleted.
      const sessionId = this.questionDraftSessions.get(id)
      return !sessionId || !snapshot || snapshot.sessions.some((session) => session.id === sessionId)
    })
    const questionDrafts = kept.length === entries.length ? this.state.questionDrafts : Object.fromEntries(kept)
    for (const id of this.questionDraftSessions.keys())
      if (!(id in questionDrafts)) this.questionDraftSessions.delete(id)
    return { conversation, questionDrafts }
  }
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  private update(value: Partial<SessionControllerState>) {
    if (this.closed) return
    this.state = { ...this.state, ...value }
    for (const notify of this.listeners) notify()
    this.publish()
    // An edited message that started or was removed meanwhile ends its edit (T3 Code).
    const sessions = value.workControl?.sessions
    if (sessions)
      this.composer.reconcileEdits((id) => {
        const work = sessions[id]
        return work?.partialQueue ? undefined : work?.queue.map((message) => message.id)
      })
  }
  /** The listed sessions `readAtMs` was last worked out for, so other updates do not visit them. */
  private readTimesOf: { sessions: SessionSummary[]; readAtMs: Record<string, number> } = { sessions: [], readAtMs: {} }

  /** `SidebarView.readAtMs` for the sessions about to be published, against the list before them. */
  private readTimes(sessions: SessionSummary[]): Record<string, number> {
    const previous = this.readTimesOf
    if (previous.sessions === sessions) return previous.readAtMs
    const wasUnread = new Set(previous.sessions.filter((session) => session.unread).map((session) => session.id))
    const readAtMs: Record<string, number> = {}
    for (const session of sessions) {
      if (session.unread) continue
      const readAt = wasUnread.has(session.id) ? Date.now() : previous.readAtMs[session.id]
      if (readAt !== undefined) readAtMs[session.id] = readAt
    }
    this.readTimesOf = { sessions, readAtMs }
    return readAtMs
  }

  /** Publishes the narrow views of the current state; each notifies only when its data changed. */
  private publish() {
    if (this.closed) return
    const { snapshot, selected, selectionPending, workControl, conversation } = this.state
    // Selection can be accepted before the connection has switched. Never mount the
    // previous Session's history or controls under the new Session's identity.
    const control = this.state.control?.sessionId === selected ? this.state.control : undefined
    const timeline = this.state.timeline?.scope.sessionId === selected ? this.state.timeline : undefined
    const sessions = snapshot?.sessions ?? []
    this.sidebar.publish({
      sessions,
      projects: snapshot?.projects ?? [],
      readAtMs: this.readTimes(sessions),
      canManage: !!this.source.sessionArchive,
      canOperate: this.source.canOperate?.()
    })
    this.frame.publish({
      dashboard: !selected && this.state.dashboard,
      selected,
      selectionPending,
      connected: !!snapshot,
      setup: snapshot?.draft,
      storage: snapshot?.storage,
      runtimeRecoveryError: snapshot?.runtimeRecoveryError,
      draftProjectId: this.state.draftProjectId,
      workspaceDraft: this.state.workspaceDraft,
      sessionIds: this.sessionIds
    })
    const block = this.block
    const work = selected ? workControl?.sessions[selected] : undefined
    const previous = this.selectedSession.read()
    const currentControl = control?.sessionId === selected && control?.epoch === snapshot?.epoch ? control : undefined
    const children = currentControl?.summary.childRequests?.map((child) => child.sessionId) ?? []
    this.childRequests.follow(snapshot?.epoch, children)
    const childControls = this.childRequests.read(children)
    // The stream gap clears actionable controls, but the same frozen transcript still shows saved status.
    const workEndedUnsaved =
      snapshot?.storage?.fault === 'writeFailed' &&
      (currentControl
        ? !currentControl.runtimePresent
        : previous.selected === selected && previous.timeline === timeline && previous.workEndedUnsaved)
    this.selectedSession.publish({
      selected,
      selectionPending,
      control,
      timeline,
      timelineRevision: this.timelineRevision,
      latestRequest: this.latestRequest,
      historyRead: this.state.timeline && !timeline ? undefined : this.state.historyRead,
      conversation,
      work,
      questionDrafts: this.state.questionDrafts,
      error: this.composerStatus.error ?? this.actionError,
      block,
      restartContinuation: this.restartContinuation,
      workEndedUnsaved,
      childApprovals: childControls.flatMap((child) =>
        child.pendingRequests
          .filter((request) => !request.question && request.status === 'pending')
          .map((request) => ({ sessionId: child.sessionId, request: { ...request, childTitle: child.summary.title } }))
      )
    })
    const turn = control?.latestTurn ?? undefined
    this.composerView.publish({
      selected,
      session: control?.summary,
      checkout: selected ? control?.checkout : snapshot?.draft?.checkout,
      turn,
      work,
      workDraft: workControl?.draft,
      workDraftCatalog: workControl?.draftCatalog,
      draftModels: selected ? undefined : workControl?.draftModels,
      configuring: isConfiguring(workControl, selected),
      stopRequested: this.stopRequested,
      context: turn ? conversation?.progress[turn.id]?.context : undefined,
      block
    })
  }
  /** The children's Requests changed: their questions join the conversation, their approvals the dock. */
  private publishChildRequests() {
    if (this.closed) return
    const { control, selected, snapshot } = this.state
    const current = control?.sessionId === selected && control?.epoch === snapshot?.epoch ? control : undefined
    const children = current?.summary.childRequests?.map((child) => child.sessionId) ?? []
    const before = this.source.conversation?.read()
    this.connection?.childControls?.(current ? this.childRequests.read(children) : [], current?.sessionId)
    // A conversation that took the children published its change, and the window with it.
    if (this.source.conversation?.read() === before) this.update(this.conversationUpdate())
  }
  /** A newer app-wide error replaces the errors of the target in view, so the latest error is the one shown. */
  setError = (error?: string) => {
    if (error !== undefined) {
      const target = this.composerTarget()
      this.composer.dismissError(target)
      this.setActionError(target)
    }
    this.update({ error })
  }
  /**
   * Records or clears the error of an action that ran for `target`, the Session
   * or draft captured when the action started. A newer error replaces that
   * target's composer error, so the latest error is the one shown there.
   */
  private setActionError(target: AttachmentTarget, error?: string) {
    const key = attachmentTargetKey(target)
    if (error !== undefined) {
      this.composer.dismissError(target)
      this.update({ actionErrors: { ...this.state.actionErrors, [key]: error } })
    } else if (key in this.state.actionErrors) {
      const actionErrors = { ...this.state.actionErrors }
      delete actionErrors[key]
      this.update({ actionErrors })
    }
  }
  /** The latest action error of the target in view, else the app-wide error. */
  get actionError() {
    const error = this.state.actionErrors[attachmentTargetKey(this.composerTarget())]
    const { selected, control } = this.state
    const tried = selected ? this.unconfirmedTries.get(selected) : undefined
    // The Turn that follows shows that the message arrived after all.
    if (tried && error === tried.error && control?.latestTurn && control.latestTurn.id !== tried.turnId)
      return this.state.error
    return error ?? this.state.error
  }
  /** Clears what `actionError` shows. A composer error stays for the screen that shows it. */
  dismissActionError = () => {
    const target = this.composerTarget()
    const error = this.state.actionErrors[attachmentTargetKey(target)]
    const { selected, control } = this.state
    const tried = selected ? this.unconfirmedTries.get(selected) : undefined
    const staleTry =
      tried !== undefined &&
      error === tried.error &&
      control?.latestTurn != null &&
      control.latestTurn.id !== tried.turnId
    if (error !== undefined && !staleTry) {
      this.setActionError(target)
      return
    }
    if (staleTry) this.setActionError(target)
    this.update({ error: undefined })
  }
  /** Clears the one error the conversation shows for the target in view, whichever kind it is. */
  dismissError = () => {
    this.composer.dismissError(this.composerTarget())
    this.dismissActionError()
  }
  /** Runs one action per key at a time, so a repeated click while it is pending sends nothing. */
  private once = async (key: string, run: () => Promise<unknown>) => {
    if (this.closed || this.pendingWork.has(key)) return
    this.pendingWork.add(key)
    try {
      await run()
    } finally {
      this.pendingWork.delete(key)
    }
  }
  questionDraft = (request: QuestionRequest): QuestionDraft => {
    const draft = this.side
      ? this.sideChats.questions.get(request.sessionId)?.get(request.id)
      : this.state.questionDrafts[request.id]
    if (draft && !request.submitting && !request.answerReceiptLost) return draft
    return {
      step: draft?.step ?? 0,
      answers: request.questions.map((question) => {
        const answer = request.answers.find((item) => item.questionId === question.id)
        return answer
          ? { ...answer, optionIds: [...answer.optionIds] }
          : { questionId: question.id, optionIds: [], text: '' }
      })
    }
  }
  setQuestionDraft = (id: string, draft: QuestionDraft) => {
    const request = this.state.conversation?.questions.find((question) => question.id === id)
    if (!request || this.closed) return
    this.questionDraftSessions.set(id, request.sessionId)
    // Review can move between questions while the submitted answers stay locked.
    const next =
      request.submitting || request.answerReceiptLost ? { ...this.questionDraft(request), step: draft.step } : draft
    if (this.side) {
      const drafts = this.sideChats.questions.get(request.sessionId) ?? new Map<string, QuestionDraft>()
      drafts.set(id, next)
      this.sideChats.questions.set(request.sessionId, drafts)
    }
    this.update({
      questionDrafts: { ...this.state.questionDrafts, [id]: next }
    })
  }
  answerQuestion = (request: QuestionRequest) => {
    const source = this.source.conversation
    if (this.closed || !source) return
    return this.submitQuestionAnswer(() =>
      source.answer(request.id, this.questionDraft(request).answers, this.commandId())
    )
  }
  retryQuestionAnswer = (id: string) => {
    const retry = this.source.conversation?.retryAnswer
    if (this.closed || !retry) return
    return this.submitQuestionAnswer(() => retry(id))
  }
  private async submitQuestionAnswer(submit: () => Promise<CommandReceipt>) {
    // A delegated child's question is answered from its parent: the refusal shows where it was
    // given, the open Session, not in the child the window does not show (sixth outside review).
    const target = this.composerTarget()
    try {
      const receipt = await submit()
      // An accepted retry clears the error its failed dispatch left, as other actions do.
      this.setActionError(target, receipt.accepted ? undefined : (receipt.error ?? 'Answer rejected'))
    } catch (error) {
      this.setActionError(target, String(error))
    }
  }
  cancelQuestion = async (id: string) => {
    const source = this.source.conversation
    const question = source?.read().questions.find((request) => request.id === id)
    if (this.closed || !source?.cancel || !question?.canCancel) return
    const target = this.composerTarget()
    try {
      const receipt = await source.cancel(id, this.commandId())
      if (!receipt.accepted) this.setActionError(target, receipt.error ?? 'Cancellation rejected')
    } catch (error) {
      this.setActionError(target, String(error))
    }
  }
  commandId = () => this.source.commandId()
  setDraft = (value: string) => this.composer.setDraft(value)

  /** Puts the message that started the last Turn back in the empty box, to write from. */
  bringBackMessage = () => {
    const sessionId = this.state.selected
    const message = userMessageOf(this.state.control?.latestTurn)
    if (!sessionId || message?.sessionId !== sessionId) return Promise.resolve()
    const restore = (text: string) => {
      // The user may have gone elsewhere or begun another message while a long one was read.
      if (this.closed || this.state.selected !== sessionId) return
      if (userMessageOf(this.state.control?.latestTurn)?.id !== message.id) return
      this.composer.restoreSent(message, text)
    }
    if (message.text.complete) {
      restore(message.text.preview)
      this.setActionError(sessionTarget(sessionId))
      return Promise.resolve()
    }
    return this.once(`bring-back:${sessionId}`, async () => {
      try {
        const text = await readSentText(this.source.historyReader, this.historyReads, message, this.sentReads.signal)
        if (hasSentReviewComments(text)) throw new Error('A message with review comments cannot be edited again.')
        restore(text)
        this.setActionError(sessionTarget(sessionId))
      } catch (error) {
        if (!this.closed) this.setActionError(sessionTarget(sessionId), readFailure(error))
      }
    })
  }

  /** The failed Turn's message can be sent again as it was. */
  canTryAgain(turn: TurnOverview) {
    const { control } = this.state
    const message = userMessageOf(turn)
    return (
      turn.status === 'failed' &&
      !turn.limit &&
      control?.latestTurn?.id === turn.id &&
      !control.summary.queue.entries.length &&
      !!message &&
      (this.source.draftScope === undefined || turn.textOnlyRetry === true) &&
      (!message.attachments?.length || !!this.composer.native)
    )
  }

  /** Cancels in-flight sent-message text reads when this controller closes. */
  private readonly sentReads = new AbortController()
  /** Each Session's try whose receipt was lost: trying that Turn again repeats the same command. */
  private readonly unconfirmedTries = new Map<string, { turnId: string; command: Command; error: string }>()

  /** Another message replaces a try whose receipt was lost. Files the engine did take stay with it. */
  private abandonTry(sessionId: string) {
    const command = this.unconfirmedTries.get(sessionId)?.command
    this.unconfirmedTries.delete(sessionId)
    if (command?.kind === 'submitAttachedMessage')
      void this.composer.native?.discardCopies(sessionId, command.attachmentIds)
  }

  /** Sends the failed Turn's message again. The draft in the composer stays. */
  tryAgain = (turn: TurnOverview) =>
    this.once(`try-again:${turn.sessionId}`, async () => {
      const message = userMessageOf(turn)
      const available = () => this.state.selected === turn.sessionId && this.canTryAgain(turn) && !this.block
      if (!message || !available()) return
      const target = sessionTarget(turn.sessionId)
      const files = message.attachments ?? []
      const native = this.composer.native
      let copies: string[] = []
      try {
        const tried = this.unconfirmedTries.get(turn.sessionId)
        let command = tried?.turnId === turn.id ? tried.command : undefined
        if (!command) {
          const text = await readSentText(this.source.historyReader, this.historyReads, message, this.sentReads.signal)
          if (files.length && native) copies = await native.copySent(turn.sessionId, message.id, files)
          // Another message may have been sent while a long one was read or its files were copied.
          // A Session left meanwhile still gets its message; the engine refuses one that no longer fits.
          if (this.closed || (this.state.selected === turn.sessionId && !available()))
            return void native?.discardCopies(turn.sessionId, copies)
          const commandId = this.commandId()
          command =
            message.skills?.length || copies.length
              ? {
                  kind: 'submitAttachedMessage',
                  commandId,
                  target: { kind: 'session', sessionId: turn.sessionId },
                  text,
                  attachmentIds: copies,
                  ...(message.skills?.length ? { skills: message.skills } : {})
                }
              : { kind: 'sendMessage', commandId, sessionId: turn.sessionId, text }
        }
        if (this.state.selected === turn.sessionId) {
          this.latestRequest++
          this.publish()
        }
        const receipt = await this.source.submit(command)
        this.unconfirmedTries.delete(turn.sessionId)
        if (!receipt.accepted && command.kind === 'submitAttachedMessage')
          void native?.discardCopies(turn.sessionId, command.attachmentIds)
        this.setActionError(target, receipt.accepted ? undefined : (receipt.error ?? 'Message was rejected'))
      } catch (error) {
        if (!this.closed && error instanceof UnconfirmedCommand) {
          const shown = `The message may not have been sent (${error.message}). Try again repeats the same message.`
          this.unconfirmedTries.set(turn.sessionId, { turnId: turn.id, command: error.command, error: shown })
          this.setActionError(target, shown)
          return
        }
        if (copies.length) void native?.discardCopies(turn.sessionId, copies)
        if (this.closed) return
        this.setActionError(target, readFailure(error))
      }
    })
  get attachmentTarget() {
    return this.composer.target
  }
  /** Sending, error and drag state of the composer target in view. */
  get composerStatus() {
    return this.composer.status(this.composerTarget())
  }
  get draftAttachments() {
    return this.composer.draftAttachments
  }
  get attachmentBlockReason() {
    return this.composer.attachmentBlockReason
  }
  removeAttachment = (id: string) => this.composer.removeAttachment(id)
  retryAttachment = (id: string) => this.composer.retryAttachment(id)
  openEditor = (target: EditorTarget, origin?: EditorOrigin) => {
    const { selected, selectionPending } = this.state
    if (!this.closed && !selectionPending && selected) this.source.editor?.open(selected, target, origin)
  }
  retryEditor = () => {
    const { selected, selectionPending } = this.state
    if (!this.closed && !selectionPending && selected) this.source.editor?.retry(selected)
  }

  /** A missed removal may belong to an off-screen Session. Check one at
   * a time, sharing the history read budget with interactive navigation. */
  private async reconcileSavedDrafts(snapshot: Snapshot, signal: AbortSignal) {
    const ids = this.composer.savedSessionIds()
    if (!ids.length) return
    const active = new Set(snapshot.sessions.map((row) => row.id))
    for (const id of ids) {
      if (signal.aborted || this.closed || this.awaitingHistorySnapshot) return
      if (!active.has(id) && id !== this.state.selected) await this.reconcileMissingSession(id, snapshot.epoch, signal)
    }
  }

  /** Archived Sessions also disappear from the active list. Their control remains readable. */
  private async reconcileMissingSession(id: string, epoch: string, signal?: AbortSignal) {
    let release
    try {
      release = signal ? await this.historyReads.wait(signal) : this.historyReads.acquire()
      if (!release || signal?.aborted) return
      await this.source.historyReader.control(id)
    } catch (error) {
      // An unavailable read is not evidence of deletion. Prefer keeping the unsent draft.
      if (
        !signal?.aborted &&
        missingSession(error, id) &&
        !this.closed &&
        !this.awaitingHistorySnapshot &&
        this.state.snapshot?.epoch === epoch &&
        this.state.selected !== id &&
        !this.state.snapshot.sessions.some((session) => session.id === id)
      )
        this.forgetSession(id)
    } finally {
      release?.()
    }
  }

  private forgetSession(id: string) {
    this.abandonTry(id)
    this.readingPositions.delete(id)
    const control = this.state.control
    if (control?.sessionId === id && control.latestTurn) this.timelineFolds.delete(`tasks:${control.latestTurn.id}`)
    this.source.editor?.remove(id)
    this.composer.removeSession(id)
    this.setActionError(sessionTarget(id))
  }

  /** The Session left the window: cancel its selection without disturbing another Session. */
  private leave(id: string, archived = false) {
    if (this.archivedSelection === id) this.archivedSelection = undefined
    // A middle request may still be waiting behind another selection's receipt.
    for (const request of this.pendingSelections) {
      if (request.id === id && !(archived && request.fromArchive)) this.pendingSelections.delete(request)
    }
    if (this.state.selected !== id) return
    this.update({ selected: undefined })
    this.clearHistory()
    void this.connection.select()
    this.paneNavigation?.leaving(id)
  }

  select = async (id?: string) => {
    await this.selectSession(id)
  }

  canFork = (session: SessionSummary | undefined, turn?: TurnOverview) => {
    if (!session || (session.worktree && session.worktree.state !== 'ready')) return false
    if (this.source.draftScope !== undefined) {
      if (!this.source.canManageSessions?.() || !session.remoteFork?.available) return false
    } else if (
      !session.providerConversationReference ||
      !this.state.snapshot?.providerChecks.some(
        (check) => check.providerInstance === session.providerInstance && check.capabilities.fork
      )
    )
      return false
    if (!turn) return session.latestTurnStatus === 'completed' || !!session.earlierForkPoint
    return (
      turn.sessionId === session.id &&
      turn.status === 'completed' &&
      (!!turn.nativeBoundary || !!turn.hasNativeBoundary || this.state.control?.latestTurn?.id === turn.id)
    )
  }

  private creatingFork = false
  createFork = async (
    sessionId: string,
    turnId: string | null = null,
    other?: {
      open?: (id: string) => void
      report?: (message?: string) => void
    }
  ) => {
    if (this.closed || this.creatingFork) return
    this.creatingFork = true
    const navigation = this.paneNavigation?.generation()
    const generation = this.selectionGeneration
    try {
      await this.workAction(
        async () => {
          const receipt = await this.source.submit({
            kind: 'createFork',
            commandId: this.commandId(),
            sessionId,
            turnId
          })
          if (receipt.accepted && receipt.sessionId && !this.closed) {
            if (generation === this.selectionGeneration && navigation === this.paneNavigation?.generation()) {
              if (other?.open) other.open(receipt.sessionId)
              else await this.select(receipt.sessionId)
            } else if (this.source.draftScope === undefined) this.restoreEngineSelection()
          }
          return receipt
        },
        undefined,
        other?.report
      )
    } finally {
      this.creatingFork = false
    }
  }

  selectSearchResult = (id: string, archived = false) => this.selectSession(id, archived)

  /** Changing focused panes does not re-open the history or invalidate a pending send. */
  async requestPaneFocus(id?: string) {
    try {
      const receipt = await this.submitSelection(id)
      if (!receipt.accepted) this.setError(receipt.error ?? 'Selection was rejected')
      return receipt.accepted && !this.closed
    } catch (error) {
      if (!this.closed) this.setError(String(error))
      return false
    }
  }

  /** The visible tab owns the history subscription. An empty or hidden tab costs no pane. */
  sideChatHistory(id?: string) {
    let pane: SessionController | undefined
    return {
      read: () => pane,
      subscribe: (notify: () => void) => {
        const source = id && this.source.createPane?.('side-chat')
        if (!source || !id) return () => {}
        const active = new SessionController(source, this.platform, this, true)
        active.showPane(id)
        const release = source.backgroundTasks?.watchSession(id)
        pane = active
        notify()
        return () => {
          pane = undefined
          release?.()
          active.close()
        }
      }
    }
  }

  /** The workspace has already obtained a selection receipt for the focus destination.
   * Its other visible panes only need local projections, never another engine selection. */
  showPane(id?: string, fromArchive = false) {
    if (!this.state.selectionPending && this.state.selected === id && !this.state.dashboard) return
    this.selectionGeneration++
    this.archivedSelection = fromArchive ? id : undefined
    void this.connection.select(id)
    this.update({ selected: id, selectionPending: false, dashboard: false, error: undefined })
    this.historyResyncs = 0
    this.openAtReadingPosition()
  }

  private openAtReadingPosition() {
    const saved = this.state.selected && this.readingPositions.get(this.state.selected)
    if (!saved || (saved.inherited && !saved.forkStart)) return this.openHistory()
    this.clearHistory()
    this.historyAnchor = saved.inherited ? saved.forkStart : saved.turnId
    this.historyItemAnchor = saved.inherited ? undefined : saved.itemId
    this.historyEntryAnchor = saved.inherited ? undefined : saved.entryId
    this.openHistory(true)
  }

  private submitSelection(id?: string) {
    return this.source.submit({ kind: 'selectSession', commandId: this.commandId(), sessionId: id ?? null })
  }

  /** A first send also selects its new Session in the engine. A late receipt
   * must follow the accepted choice without replaying navigation in the UI. */
  private restoreEngineSelection() {
    const generation = this.selectionGeneration
    this.selectionQueue = this.selectionQueue.then(async () => {
      if (this.closed) return
      const active = this.paneNavigation?.active() ?? this
      const id = (active.owner ?? active) === (this.owner ?? this) ? active.read().selected : this.state.selected
      try {
        const receipt = await this.submitSelection(id)
        if (!receipt.accepted) throw new Error(receipt.error ?? 'Selection was rejected')
      } catch (error) {
        if (
          !this.closed &&
          generation === this.selectionGeneration &&
          id === this.state.selected &&
          !this.actionError &&
          !this.composerStatus.error
        )
          this.setError(error instanceof Error ? error.message : String(error))
      }
    })
  }

  openDashboard = () => this.selectSession(undefined, false, true)

  private selectSession(id?: string, fromArchive = false, dashboard = false): Promise<boolean> {
    if (this.closed) return Promise.resolve(false)
    const other = !dashboard && this.paneNavigation?.redirect(id)
    if (other) {
      if (other.read().selected === id && !other.read().dashboard) return other.paneNavigation!.focus()
      return other.selectSession(id, fromArchive)
    }
    const currentPane = this.paneNavigation?.begin()
    let opened = false
    let accepted = false
    const request = { id, fromArchive }
    this.pendingSelections.add(request)
    const generation = ++this.selectionGeneration
    this.update({ selectionPending: true })
    this.selectionQueue = this.selectionQueue
      .catch(() => {})
      .then(async () => {
        if (this.closed || !this.pendingSelections.has(request)) return
        const receipt = await this.submitSelection(id)
        accepted = receipt.accepted
        if (this.closed || !this.pendingSelections.has(request)) return
        if (currentPane && !currentPane()) return
        if (!receipt.accepted) {
          if (generation === this.selectionGeneration) this.setError(receipt.error ?? 'Selection was rejected')
          return
        }
        await this.connection.select(id)
        if (this.closed || !this.pendingSelections.has(request) || (currentPane && !currentPane())) return
        // A first-message receipt can create a visible tab while this choice is in flight.
        const visible = !dashboard && this.paneNavigation?.redirect(id)
        if (visible) {
          await visible.paneNavigation!.focus()
          return
        }
        if (fromArchive || id !== this.archivedSelection)
          this.archivedSelection =
            fromArchive && !this.state.snapshot?.sessions.some((session) => session.id === id) ? id : undefined
        if (id && !fromArchive && generation === this.selectionGeneration) {
          const projectId = this.state.snapshot?.sessions.find((row) => row.id === id)?.projectId
          if (projectId && this.source.draftScope === undefined) rememberProject(projectId)
        }
        this.update({
          selected: id,
          dashboard,
          ...(generation === this.selectionGeneration ? { error: undefined } : {})
        })
        this.historyResyncs = 0
        // A renewal still in flight stays pending: its snapshot rereads this
        // Session's control, which may report Requests this read missed.
        this.openAtReadingPosition()
        opened = true
      })
      .catch((error: unknown) => {
        if (generation === this.selectionGeneration) this.setError(String(error))
      })
      .finally(() => {
        this.pendingSelections.delete(request)
        // An archive or deletion can invalidate the target after the engine
        // switched and the connection cleared the previous question projection.
        if (accepted && !opened && !this.closed) {
          this.connection.control?.(this.state.control)
          this.publishChildRequests()
          this.restoreEngineSelection()
        }
        if (generation !== this.selectionGeneration) return
        this.update({ selectionPending: false })
        if (!currentPane || currentPane()) this.paneNavigation?.selected()
      })
    return this.selectionQueue.then(() => opened && !this.closed && generation === this.selectionGeneration)
  }

  /**
   * A clicked notification opens its Session as it is now. A Session deleted or archived since
   * opens New session instead and says that it no longer exists. A click that starts the app
   * waits for the first snapshot.
   */
  openFromNotification = async (id: string) => {
    await this.firstSnapshot()
    if (this.closed) return
    if (this.state.snapshot?.sessions.some((session) => session.id === id)) return this.select(id)
    await this.select()
    if (!this.closed) this.setError('The session from this notification no longer exists.')
  }

  private firstSnapshot(): Promise<void> {
    if (this.state.snapshot) return Promise.resolve()
    return new Promise((resolve) => {
      const stop = this.subscribe(() => {
        if (!this.state.snapshot) return
        stop()
        resolve()
      })
    })
  }

  /** Opens an archived Session to read its history; sending waits for a restore. */
  // A reference may outlive the sidebar row. Look up that one Session
  // on its own computer without selecting it, marking it read or opening the tray.
  archivedReference = async (id: string, signal: AbortSignal) => {
    const epoch = this.state.snapshot?.epoch
    if (this.closed || !epoch) return
    const release = await this.historyReads.wait(signal)
    if (!release) return
    try {
      if (this.closed || signal.aborted) return
      const row = await readRelative(this, id, epoch)
      if (this.closed || signal.aborted || this.state.snapshot?.epoch !== epoch) return
      if (row?.id === id && row.archive && !row.delegatedBy && !row.sideChatParentId) return row.title
    } finally {
      release()
    }
  }

  openArchived = async (id: string) => {
    await this.selectSession(id, true)
  }

  prepareArchiveUndo(sessionId: string, title: string) {
    const selectionGeneration = this.paneNavigation?.generation() ?? this.selectionGeneration
    const wasOpen = this.state.selected === sessionId && !this.state.dashboard && !this.state.selectionPending
    return () => {
      if (!(this.owner ?? this).closed) this.archiveUndo.offer({ sessionId, title, wasOpen, selectionGeneration })
    }
  }

  /** Takes back the archive just made; a Session that was open opens again. */
  undoArchive = () => {
    const archived = this.archiveUndo.take()
    const archive = this.source.sessionArchive
    if (!archived || !archive) return Promise.resolve()
    const { sessionId, wasOpen, selectionGeneration } = archived
    return this.once(`restore:${sessionId}`, async () => {
      let restored = false
      await this.workAction(async () => {
        const receipt = await archive.restore(sessionId)
        restored = receipt.accepted
        return receipt
      }, sessionTarget(sessionId))
      // Leaving on archive preserves the generation. Selecting a Session or Dashboard advances it.
      if (
        restored &&
        wasOpen &&
        selectionGeneration === (this.paneNavigation?.generation() ?? this.selectionGeneration)
      )
        await this.select(sessionId)
    })
  }

  /** Restores the open archived Session; a refusal shows where its composer is. */
  restoreSelected = () => {
    const { selected } = this.state
    const archive = this.source.sessionArchive
    if (!selected || !archive) return Promise.resolve()
    return this.once(`restore:${selected}`, () => this.workAction(() => archive.restore(selected)))
  }

  /**
   * Submits a command; its error belongs to the target in view when it started,
   * where the user acted. A sidebar action on another Session (rename, delete,
   * pin) therefore reports where the user is, as T3 Code's toasts do, rather
   * than inside a Session the user may not open again.
   */
  action = (command: Command, report = this.actionFeedback()) =>
    this.runAction(() => this.source.submit(command), 'Action was rejected', report)

  actionFeedback(target = this.composerTarget()) {
    return (message?: string) => this.setActionError(target, message)
  }

  private async runAction(action: () => Promise<CommandReceipt>, fallback: string, report: (message?: string) => void) {
    if (this.closed) return false
    try {
      const receipt = await action()
      report(receipt.accepted ? undefined : (receipt.error ?? fallback))
      return receipt.accepted
    } catch (error) {
      report(String(error))
      return false
    }
  }

  get restartContinuation(): RestartContinuation | undefined {
    const { selected, selectionPending, snapshot, control } = this.state
    if (!selected || selectionPending || !snapshot || snapshot.storage?.error || snapshot.runtimeRecoveryError)
      return undefined
    if (control?.sessionId !== selected || !control.restartContinuation) return undefined
    const offer = control.restartContinuation
    return control.latestTurn?.id === offer.turnId &&
      control.latestTurn.status === 'interrupted' &&
      !control.runtimePresent
      ? offer
      : undefined
  }

  continueRestart = (sessionId: string, turnId: string) => {
    const offer = this.restartContinuation
    if (this.closed || offer?.sessionId !== sessionId || offer.turnId !== turnId || !offer.canContinue || this.block)
      return
    return this.once(`continue:${sessionId}`, () =>
      this.action({ kind: 'continueInterruptedTurn', commandId: this.commandId(), sessionId, turnId })
    )
  }

  /** Steer the current Turn with a queued message; a repeated click while it is pending sends nothing. */
  steerQueued = (sessionId: string, messageId: string, expectedTurnId: string) => {
    const work = this.source.workControl
    if (this.closed || !work?.steerQueued) return
    return this.once(`steer:${sessionId}:${messageId}`, () =>
      this.workAction(
        () => work.steerQueued!(sessionId, messageId, this.commandId(), expectedTurnId),
        sessionTarget(sessionId)
      )
    )
  }

  /** Resume a paused queue; true when the engine accepted it. Its error belongs to that Session. */
  resumeQueue = async (sessionId: string) => {
    const work = this.source.workControl
    if (this.closed || !work) return false
    const target = sessionTarget(sessionId)
    try {
      const receipt = await work.resume(sessionId, this.commandId())
      this.setActionError(target, receipt.accepted ? undefined : (receipt.error ?? 'Work control rejected'))
      return receipt.accepted
    } catch (error) {
      this.setActionError(target, String(error))
      return false
    }
  }

  /** Delete a queued message; a repeated click while it is pending sends nothing. */
  removeQueued = (sessionId: string, messageId: string) => {
    const work = this.source.workControl
    if (this.closed || !work) return
    return this.once(`remove:${sessionId}:${messageId}`, () =>
      this.workAction(() => work.remove(sessionId, messageId, this.commandId()), sessionTarget(sessionId))
    )
  }

  /** Cancel auto-continue; a repeated click while it is pending sends nothing. */
  cancelRestart = (sessionId: string, turnId: string) => {
    const offer = this.restartContinuation
    if (this.closed || offer?.sessionId !== sessionId || offer.turnId !== turnId || offer.autoContinueAt === undefined)
      return
    return this.once(`cancel-continue:${sessionId}`, () =>
      this.action({ kind: 'cancelRestartContinuation', commandId: this.commandId(), sessionId, turnId })
    )
  }

  /** Continue a Turn stopped by a usage limit now; a repeated click while it is pending sends nothing. */
  resumeLimited = (sessionId: string, turnId: string) =>
    this.once(`resume-limited:${sessionId}`, () =>
      this.action({ kind: 'resumeLimitedTurn', commandId: this.commandId(), sessionId, turnId })
    )

  /**
   * Cancels a request to archive the Session once its delegated tasks end (GEN-69); a refusal shows
   * with the Session. A repeated click while it is pending sends nothing.
   */
  cancelArchiveWait = (sessionId: string) => {
    const archive = this.source.sessionArchive
    if (!archive) return Promise.resolve()
    return this.once(`cancel-archive:${sessionId}`, () =>
      this.workAction(() => archive.cancelArchiveWait(sessionId), sessionTarget(sessionId))
    )
  }

  /** Resume at reset, or Cancel it, for a Turn stopped by a usage limit. */
  setLimitAutoResume = (sessionId: string, turnId: string, enabled: boolean) =>
    this.once(`limit-auto-resume:${sessionId}`, () =>
      this.action({ kind: 'setLimitAutoResume', commandId: this.commandId(), sessionId, turnId, enabled })
    )

  get block(): SendBlock | undefined {
    const { snapshot, control, selected, selectionPending, configurePending, workspaceDraft } = this.state
    const setup = snapshot?.draft
    const providers = this.source.providers?.read()
    const instanceId = selected ? control?.summary.providerInstance : providers?.selectedId
    const instance = providers?.instances.find((entry) => entry.id === instanceId)
    const provider = instance?.provider ?? control?.summary.provider ?? setup?.provider ?? 'Codex'
    const turn = control?.latestTurn
    if (!snapshot) return { kind: 'connecting' }
    if (this.source.canOperate && !this.source.canOperate())
      return { kind: 'engine', reason: 'This session is read-only while access is unavailable.', continuable: false }
    if (!selected && !setup && this.source.prepareStart) return { kind: 'no-target' }
    if (snapshot.storage?.error)
      return { kind: snapshot.storage.fault === 'writeFailed' ? 'saving-stopped' : 'history-unavailable' }
    if (snapshot.runtimeRecoveryError)
      return { kind: 'engine', reason: snapshot.runtimeRecoveryError, continuable: true }
    if (selectionPending) return { kind: 'switching' }
    // A New session configuration waits for the draft only, never for a Session the user opens meanwhile.
    if (configurePending && !selected) return { kind: 'updating-target' }
    if (this.composerStatus.sending) return { kind: 'sending' }
    if (selected && !control) return { kind: 'loading-session' }
    if (selected && control?.summary.archive) return { kind: 'archived' }
    if (selected) {
      const { sessions } = snapshot
      // SessionChanged may update the reason or shift the row's position.
      if (sessions[this.selectedSummaryIndex]?.id !== selected)
        this.selectedSummaryIndex = sessions.findIndex((row) => row.id === selected)
      const row = sessions[this.selectedSummaryIndex]
      const reason = row?.continuationUnavailableReason
      // The provider confirms a new conversation after its first Turn starts. Until then the reason is not final,
      // unless its provider instance has already been removed.
      const confirming =
        row?.providerConversationReference === null &&
        (turn?.status === 'working' || turn?.status === 'stopping') &&
        (!this.source.providers || Boolean(instance))
      if (reason && !confirming) return { kind: 'engine', reason, continuable: false }
    }
    if (
      providers?.updates?.entries.some((entry) => entry.providerInstance === instanceId && entry.state === 'updating')
    )
      return { kind: 'provider-updating', provider }
    const compatibility = setup?.availability?.compatibility
    const incompatible = instance?.status === 'incompatible' ? instance.reason : undefined
    const versionRefusal = this.source.providers
      ? incompatible
      : compatibility?.status === 'broken'
        ? compatibility.message
        : undefined
    if (versionRefusal) return { kind: 'engine', reason: versionRefusal, continuable: true }
    if (turn?.status === 'working' || turn?.status === 'stopping') return { kind: 'turn-working' }
    // Session control reports a close in progress here. Quiet attachments allow Send.
    if (control?.runtimePresent) return { kind: 'turn-finishing' }
    const managedTarget =
      !this.state.draftProjectId && workspaceDraft.value === this.source.workspaces?.managedWorkspace
    if (!selected && setup && !workspaceDraft.value && !managedTarget) return { kind: 'no-target' }
    if (!selected && setup && (!setup.selection || setup.checking || setup.error))
      return { kind: 'setup-incomplete', provider }
    if (!selected && setup && !workspaceDraft.checked) return { kind: 'target-unchecked', provider }
    return undefined
  }

  private composerTarget(): AttachmentTarget {
    return this.state.selected ? { kind: 'session', id: this.state.selected } : { kind: 'draft', id: 'new' }
  }

  private readonly forkWaits = new Set<() => void>()

  private cancelForkWaits() {
    for (const cancel of this.forkWaits) cancel()
  }

  private waitForFork(id: string, turnId: string) {
    // The host confirms binding without revealing its provider reference.
    return new Promise<string | undefined>((resolve, reject) => {
      let reading = false
      let listed = false
      let checkedSequence = -1
      let control: SessionControl | undefined
      const finish = (error?: Error, failedItem?: string) => {
        if (!this.forkWaits.delete(cancel)) return
        clearTimeout(timer)
        stop()
        if (error) reject(error)
        else resolve(failedItem)
      }
      const cancel = () => finish(new Error('Could not confirm the fork. Retry the message to check again.'))
      const read = () => {
        if (reading) return
        reading = true
        void this.source.historyReader.control(id).then((value) => {
          if (!this.forkWaits.has(cancel)) return
          reading = false
          control = value
          check()
        }, cancel)
      }
      const check = () => {
        const snapshot = this.state.snapshot
        if (this.closed || this.awaitingHistorySnapshot || !snapshot || snapshot.storage?.error) return cancel()
        const session = snapshot.sessions.find((row) => row.id === id)
        // A new remote fork can already be open and writable while the
        // sidebar still shows the source alone. A later removal is different.
        if (session) listed = true
        else if (listed || this.source.draftScope === undefined) return cancel()
        if (!control) return
        if (snapshot.epoch !== control.epoch) return cancel()
        const live = this.state.control
        if (live?.sessionId === id && live.epoch === control.epoch && live.sequence > control.sequence) control = live
        if (control.summary.providerConversationReference || control.summary.remoteFork?.bound) return finish()
        const turn = control.latestTurn
        if (turn?.id !== turnId) return cancel()
        if (turn.status === 'working' || turn.status === 'stopping') {
          if (!session || snapshot.sequence < control.sequence) return
          if (session.providerConversationReference || session.remoteFork?.bound) return finish()
          if (session.latestTurnStatus === 'working' || session.latestTurnStatus === 'stopping') return
          // A partial snapshot can be newer solely because another Session
          // changed. Only a settled control for this Turn proves failure.
          if (!reading && checkedSequence < snapshot.sequence) {
            checkedSequence = snapshot.sequence
            read()
          }
          return
        }
        if (!turn.userMessage) return cancel()
        finish(undefined, turn.userMessage.id)
      }
      // A silent transport may never deliver either the control read or an error.
      // End only the local wait. Retry reuses the same command id.
      const timer = setTimeout(cancel, 60_000)
      const stop = this.subscribe(check)
      this.forkWaits.add(cancel)
      check()
      if (this.forkWaits.has(cancel)) read()
    })
  }

  private composerContext = () => {
    const { selected, control } = this.state
    const navigation = this.paneNavigation?.generation()
    const selectionGeneration = this.selectionGeneration
    const draftOwner = this.owner ?? this
    const configureGeneration = draftOwner.configureGeneration
    const target = this.composerTarget()
    const currentTarget = () =>
      !this.closed &&
      selectionGeneration === this.selectionGeneration &&
      attachmentTargetKey(this.composerTarget()) === attachmentTargetKey(target)
    return {
      target,
      isCurrent: currentTarget,
      canSubmitDraft: () => currentTarget() && configureGeneration === draftOwner.configureGeneration,
      prepareLaunch: selected ? undefined : this.branches.prepareLaunch,
      draftRevision: selected ? undefined : (this.state.snapshot?.draft?.workModeRevision ?? null),
      turnId: control?.latestTurn?.id,
      block: this.block,
      archived: !!control?.summary.archive,
      beforeSend: (mode: ComposerSendMode) => {
        // Sending acts on the errors in view; they stay with no other target.
        this.setActionError(target)
        if (this.state.error) this.setError()
        if (selected) this.abandonTry(selected)
        // The user sees their own message: a send or steer returns the open Session to its
        // latest Turn, wherever its reader was. A queued message starts no Turn yet, so the
        // reader keeps their place, as in T3 Code.
        if (selected && mode !== 'queue' && currentTarget()) {
          this.latestRequest++
          this.publish()
        }
      },
      waitForFork:
        selected &&
        control?.summary.fork &&
        !control.summary.providerConversationReference &&
        !control.summary.remoteFork?.bound
          ? (turnId: string) => this.waitForFork(selected, turnId)
          : undefined,
      firstMessageAccepted: (sessionId: string) => {
        const window = this.owner ?? this
        const focused = window.paneNavigation?.active() ?? this
        if (currentTarget() && focused === this && navigation === this.paneNavigation?.generation())
          void this.select(sessionId)
        else {
          if (currentTarget()) this.paneNavigation?.received(sessionId)
          window.restoreEngineSelection()
        }
      }
    }
  }

  send = (mode?: ComposerSendMode, expectedTurnId?: string) => this.composer.send(mode, expectedTurnId)

  /** Runs a work action; its error belongs to `target`, the target in view when it started by default. */
  workAction = async (
    action: () => Promise<CommandReceipt>,
    target = this.composerTarget(),
    report = this.actionFeedback(target)
  ) => {
    await this.runAction(action, 'Work control rejected', report)
  }
  /**
   * Asks the providers for their plan limits again. It is no composer action, so an accepted
   * refresh clears no composer error; a refused or failed one is reported app-wide.
   */
  refreshUsageLimits = async (reason: 'open' | 'manual' = 'manual') => {
    const providers = this.source.providers
    if (this.closed || !providers?.refreshUsageLimits) return
    try {
      const receipt = await providers.refreshUsageLimits(this.commandId(), reason)
      if (!receipt.accepted) this.update({ error: receipt.error ?? 'Usage limits could not be refreshed' })
    } catch (error) {
      this.update({ error: String(error) })
    }
  }
  /**
   * Saves Keep awake's mode (GEN-44); the host applies the saved value and the cup follows its
   * status, so a refused save leaves the earlier mode in use and says so app-wide.
   */
  setKeepAwake = async (mode: KeepAwakeMode) => {
    const keepAwake = this.source.keepAwake
    if (this.closed || !keepAwake) return
    let reason: string | undefined
    try {
      const receipt = await keepAwake.setMode(mode, this.commandId())
      if (!receipt.accepted) reason = receipt.error ?? 'The save was refused.'
    } catch (error) {
      reason = String(error)
    }
    if (reason !== undefined && !this.closed)
      this.setError(`Keep awake could not be saved. ${reason} The last saved mode is still in use.`)
  }
  private usageWatchers = 0
  private usageWatchInFlight = 0
  private usageWatchOverlapped = false
  private usageWatchSent = false
  private readonly ownUsageWatchers = new Set<() => void>()
  /** Reconcile window-wide usage-limit watch state; if transitions overlap in flight, re-assert final state on settle. */
  private syncUsageWatch(force = false) {
    const root = this.owner ?? this
    const providers = root.source.providers
    if (root.closed || !providers?.watchUsageLimits) return
    const desired = root.usageWatchers > 0
    if (!force && desired === root.usageWatchSent) return
    if (root.usageWatchInFlight > 0) root.usageWatchOverlapped = true
    root.usageWatchInFlight++
    root.usageWatchSent = desired
    void providers
      .watchUsageLimits(desired, root.commandId())
      .catch((error) => {
        if (!root.closed) root.update({ error: String(error) })
      })
      .finally(() => {
        root.usageWatchInFlight--
        if (root.usageWatchInFlight === 0 && root.usageWatchOverlapped) {
          root.usageWatchOverlapped = false
          root.syncUsageWatch(true)
        }
      })
  }
  /**
   * A view that shows the plan limits holds a watch while it is open; the engine refreshes them every
   * five minutes only while at least one does (usage-limits spec). The lease count is shared across
   * all panes of a window so closing one popover or pane never stops another pane's watch or leaks it.
   */
  watchUsageLimits = () => {
    const root = this.owner ?? this
    const providers = root.source.providers
    if (this.closed || root.closed || !providers?.watchUsageLimits) return () => {}
    root.usageWatchers++
    root.syncUsageWatch()
    let released = false
    const release = () => {
      if (released) return
      released = true
      this.ownUsageWatchers.delete(release)
      root.usageWatchers = Math.max(0, root.usageWatchers - 1)
      root.syncUsageWatch()
    }
    this.ownUsageWatchers.add(release)
    return release
  }
  configureWork = (patch: Partial<WorkOptions>) => {
    const id = this.state.selected
    const source = this.source.workControl
    if (id && source?.configure)
      return this.workAction(() => source.configure!(id, patch, this.commandId()), sessionTarget(id))
  }
  /** A Stop applies while the engine still shows its Turn working; its own update then takes over. */
  get stopRequested() {
    const { selected, control } = this.state
    const turn = control?.latestTurn
    return (
      selected !== undefined &&
      control?.sessionId === selected &&
      turn?.status === 'working' &&
      this.stopRequests.get(selected)?.turnId === turn.id
    )
  }
  /** One interrupt per Session and Turn until the engine answers; a refusal offers Stop again. */
  stop = async () => {
    const { selected: sessionId, control } = this.state
    const turn = control?.latestTurn
    if (
      this.closed ||
      !sessionId ||
      control?.sessionId !== sessionId ||
      turn?.status !== 'working' ||
      this.stopRequested
    )
      return
    clearTimeout(this.stopRequests.get(sessionId)?.timer)
    const release = () => {
      if (this.stopRequests.get(sessionId) !== request) return
      clearTimeout(request.timer)
      this.stopRequests.delete(sessionId)
      if (this.state.selected === sessionId) this.publish()
    }
    const request = { turnId: turn.id, timer: setTimeout(release, STOP_ACKNOWLEDGE_MS) }
    this.stopRequests.set(sessionId, request)
    this.publish()
    let error: string | undefined
    try {
      const receipt = await this.source.submit({
        kind: 'interrupt',
        commandId: this.commandId(),
        sessionId,
        turnId: request.turnId
      })
      if (!receipt.accepted) error = receipt.error ?? 'Action was rejected'
    } catch (failure) {
      error = String(failure)
    }
    if (this.stopRequests.get(sessionId) !== request) return
    this.setActionError(sessionTarget(sessionId), error)
    if (error !== undefined) release()
  }

  /**
   * The Project's last used model, only while its provider is ready to run and offers it.
   */
  private usableLastModel(projectId: string) {
    const last = lastUsedModel(this.state.snapshot?.sessions ?? [], projectId)
    const instance = this.source.providers?.read().instances.find((entry) => entry.id === last?.instance)
    const usable = instance?.status === 'ready' || instance?.status === 'unsupported'
    return last && usable && instance.models.some((entry) => entry.id === last.model) ? last : undefined
  }

  configure = (
    model: string | null = null,
    effort: string | null = null,
    path = this.state.workspaceDraft.value,
    projectId = this.state.draftProjectId,
    applyDefault = false
  ): Promise<void> => {
    if (this.owner) return this.owner.configure(model, effort, path, projectId, applyDefault)
    const generation = ++this.configureGeneration
    const target: AttachmentTarget = { kind: 'draft', id: 'new' }
    this.update({ configurePending: true })
    this.configureQueue = this.configureQueue
      .catch(() => {})
      .then(async () => {
        if (this.closed) return
        let notice: string | undefined
        const pinned = applyDefault && projectId ? projectModel(projectId) : undefined
        const providers = this.source.providers
        if (pinned && providers) {
          this.draftModel = pinned
          const state = providers.read()
          if (state.instances.some((instance) => instance.id === pinned.instance)) {
            if (state.selectedId !== pinned.instance) {
              const switched = await providers.select(pinned.instance, this.commandId())
              if (!switched.accepted) throw new Error(switched.error ?? 'Project provider unavailable')
              if (this.closed || generation !== this.configureGeneration) return
            }
            model = pinned.model
          } else {
            model = null
            notice = 'Project provider unavailable. Clear the project default or choose another provider.'
          }
        } else if (applyDefault && projectId && providers) {
          // Entering another Project, or returning after its last used model changed, suggests what
          // its newest work used (GitHub #6) only when it can run now. A suggestion is no choice of
          // the user's, so it never reports a problem.
          const last = this.usableLastModel(projectId)
          const enteredProject = projectId !== this.state.snapshot?.draft?.projectId
          const lastModelChanged =
            this.draftModel !== undefined &&
            (last?.instance !== this.draftModel.instance || last?.model !== this.draftModel.model)
          if (enteredProject || lastModelChanged) {
            if (last) {
              const state = providers.read()
              let ready = state.selectedId === last.instance
              if (!ready) {
                try {
                  ready = (await providers.select(last.instance, this.commandId())).accepted
                } catch {
                  ready = false
                }
              }
              if (this.closed || generation !== this.configureGeneration) return
              if (ready) {
                model = last.model
                this.draftModel = last
              } else {
                this.draftModel = undefined
              }
            } else {
              this.draftModel = undefined
            }
          }
        } else if (applyDefault) {
          this.draftModel = undefined
        }
        const receipt = await this.source.submit({
          kind: 'configure',
          commandId: this.commandId(),
          workspace: path,
          projectId,
          model,
          effort
        })
        if (generation !== this.configureGeneration) return
        this.setActionError(target, receipt.accepted ? notice : (receipt.error ?? 'Setup was rejected'))
        if (receipt.accepted && applyDefault) rememberProject(projectId, true)
        // A remote model change updates a host-reviewed template. Only a local
        // folder selection is paired with desiredProjectId and needs this check.
        if (receipt.accepted && !this.source.prepareStart)
          this.update({
            workspaceDraft: {
              ...this.state.workspaceDraft,
              checked: this.state.workspaceDraft.value === path && this.desiredProjectId === projectId
            }
          })
      })
      .catch((error: unknown) => {
        if (generation === this.configureGeneration) this.setActionError(target, String(error))
      })
      .finally(() => {
        if (generation === this.configureGeneration) this.update({ configurePending: false })
      })
    return this.configureQueue
  }

  prepareRemoteDraft = async (choice: 'initial' | 'open' | { id: string }, project?: Project | null) => {
    const owner = this.owner ?? this
    const previous = owner.remoteDraft
    const { snapshot } = this.state
    if (!this.source.prepareStart || !snapshot || this.closed || this.source.canOperate?.() === false) return
    if (choice === 'initial' && (previous?.id || snapshot.draft)) return

    const target = { kind: 'draft', id: 'new' } as const
    const picked = typeof choice === 'object'
    const retained = !project || project.id === previous?.projectId ? previous : undefined
    const id = picked ? choice.id : retained?.id
    // The grant restores the text after a reload or host switch, but the reviewed
    // template lives only in this window. Never bind that text to the newest Session.
    if (!id && !project && this.composer.readDraft(target)) return
    const projectId = retained ? retained.projectId : (project?.id ?? this.state.draftProjectId)
    const rows = listedSessions(snapshot.sessions.filter((row) => !row.archive))
    // Match the picker's newest-first order only for a new choice. An existing
    // template that disappeared or moved must not redirect an unsent message.
    const row = id
      ? rows.find((row) => row.id === id && (picked || row.projectId === projectId))
      : rows
          .filter((row) => !projectId || row.projectId === projectId)
          .sort((a, b) => b.createdAtMs - a.createdAtMs || a.id.localeCompare(b.id))[0]
    const request = { id: row?.id ?? id, projectId: row ? row.projectId : projectId }
    owner.remoteDraft = request
    this.setActionError(target)
    if (!row) {
      this.source.clearStart?.()
      if (id) this.setActionError(target, 'Choose a session and review its settings before starting.')
      else if (projectId) this.setActionError(target, 'Start a session in this project on the host first.')
      return
    }
    try {
      await this.source.prepareStart(row.id)
    } catch (error) {
      if (!this.closed && owner.remoteDraft === request)
        this.setActionError(target, error instanceof Error ? error.message : 'Check the project on the other computer.')
    }
  }

  openDraft = async (project?: Project | null): Promise<void> => {
    const other = this.paneNavigation?.redirect()
    if (other) return other.openDraft(project)
    const pending = this.select()
    const generation = this.selectionGeneration
    await pending
    if (generation !== this.selectionGeneration || this.state.selected !== undefined) return
    if (this.source.prepareStart) return this.prepareRemoteDraft('open', project)
    const returning = project === undefined
    if (returning) {
      if (this.composer.readDraft() || this.composer.readSkills().length || this.draftAttachments.length) return
      const last = lastProject()
      project = this.state.snapshot?.projects.find((p) => p.id === last)
    }
    if (
      project &&
      project.id === this.state.draftProjectId &&
      this.state.workspaceDraft.checked &&
      this.state.workspaceDraft.value === project.root &&
      !this.state.snapshot?.draft?.error
    ) {
      const pinned = projectModel(project.id)
      const draft = this.state.snapshot?.draft
      if (pinned) {
        if (draft?.providerInstance === pinned.instance && draft.selection?.model === pinned.model) return
      } else {
        const owner = this.owner ?? this
        // A same-target configure without a model forces a provider refresh. Only
        // revisit a suggestion we actually applied and can now replace.
        const previous = owner.draftModel
        if (!previous) return
        const last = owner.usableLastModel(project.id)
        if (!last || (last.instance === previous.instance && last.model === previous.model)) return
      }
    }
    if (project) await this.chooseTarget(project.root, project.id)
    else if (this.source.workspaces && !this.source.workspaces.fixtureFolder) {
      const { draftProjectId, workspaceDraft, snapshot, configurePending } = this.state
      const workspace = this.source.workspaces.managedWorkspace
      // Keep the user's chosen draft project when returning to the New session tab;
      // only fall back to the managed workspace when no project is chosen or recovery is needed.
      if (
        (project === null && !!draftProjectId) ||
        (!draftProjectId &&
          (!workspaceDraft.checked || workspaceDraft.value !== workspace || configurePending || snapshot?.draft?.error))
      )
        await this.chooseTarget(workspace, null)
    }
  }
  chooseTarget = async (path: string, projectId: string | null): Promise<void> => {
    if (this.owner) return this.owner.chooseTarget(path, projectId)
    if (path !== this.state.workspaceDraft.value || projectId !== this.state.draftProjectId) {
      this.branches.clearDraftChoice()
      this.branches.draftTargetChanged()
    }
    this.desiredProjectId = projectId
    this.update({ draftProjectId: projectId, workspaceDraft: { value: path, checked: false } })
    await this.configure(null, null, path, projectId, true)
  }
  /**
   * Where the first message works in a Git project (GEN-74). A worktree has its own checkout, so
   * the pending branch of the project's checkout is forgotten.
   */
  chooseWorkspace = async (choice: WorkspaceChoice) => {
    const draft = this.state.snapshot?.draft
    if (!draft) return
    if (choice.kind !== 'checkout') this.branches.clearDraftChoice()
    await this.action({
      kind: 'chooseDraftWorkspace',
      commandId: this.commandId(),
      choice,
      expectedDraftRevision: draft.workModeRevision
    })
  }
  chooseFolder = async () => {
    const target = this.composerTarget()
    try {
      const path = await this.platform.chooseWorkspace()
      if (path) await this.chooseTarget(path, null)
    } catch (error) {
      this.setActionError(target, String(error))
    }
  }
  addProject = async () => {
    const target = this.composerTarget()
    try {
      const path = await this.platform.chooseWorkspace()
      if (!path) return
      const receipt = await this.source.submit({ kind: 'addProject', commandId: this.commandId(), folder: path })
      if (!receipt.accepted || !receipt.projectId) {
        this.setActionError(target, receipt.error ?? 'Project could not be added')
        return
      }
      await this.chooseTarget(path, receipt.projectId)
    } catch (error) {
      this.setActionError(target, String(error))
    }
  }
  /** Answers an approval of the open Session, or of its delegated child `sessionId` (GEN-69). */
  answer = async (requestId: string, optionId: string, sessionId?: string) => {
    const session = sessionId ?? this.state.control?.summary.id
    if (session)
      await this.action({
        kind: 'answerRequest',
        commandId: this.commandId(),
        sessionId: session,
        requestId,
        optionId
      })
  }
  close() {
    // Release any window-shared usage-limit watches held by this pane before teardown.
    for (const release of [...this.ownUsageWatchers]) release()
    this.ownUsageWatchers.clear()
    // Teardown releases history and sources without publishing to listeners.
    this.closed = true
    this.sentReads.abort()
    for (const id of [...this.unconfirmedTries.keys()]) this.abandonTry(id)
    for (const { timer } of this.stopRequests.values()) clearTimeout(timer)
    this.stopRequests.clear()
    this.clearHistory()
    this.draftCheck?.abort()
    this.composer.close()
    this.childRequests.close()
    this.childHistories.reset()
    this.stopDraft?.()
    this.sessionBranches.close()
    this.worktrees.close()
    if (!this.owner) this.sideChats.close()
    if (!this.owner) this.archiveUndo.close()
    if (!this.owner) this.timelineFolds.clear()
    this.cancelForkWaits()
    this.stopComposer?.()
    this.stopProviders?.()
    this.stopWorkControl?.()
    this.stopConversation?.()
    this.selectionGeneration++
    this.configureGeneration++
    this.connection.close()
    this.listeners.clear()
    this.sidebar.close()
    this.frame.close()
    this.selectedSession.close()
    this.composerView.close()
  }
}
