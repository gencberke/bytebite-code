import { attachmentTargetKey } from '../app-source/attachment-source.ts'
import type {
  Command,
  Project,
  RestartContinuation,
  SessionControl,
  Snapshot,
  HistoryTextValue
} from '../generated/contracts'
import { SessionHistoryState } from './session-history-state.ts'
import { HistoryCacheBudget, HistoryReadPool } from './history-cache-budget.ts'
import type { PlatformSource } from '../app-source/platform-source'
import type { SessionConnection, SessionSource } from '../app-source/session-source'
import type { ComposerBlock } from '../components/composer/composer-availability'
import type { ConversationState, QuestionAnswer, QuestionRequest } from '../app-source/conversation-source'
import type { MockWorkspaceState } from '../app-source/workspace-source'
import type { WorkControlState, WorkOptions } from '../app-source/work-control-source'
import type { CommandReceipt } from '../generated/contracts'
import type { ProviderState } from '../app-source/provider-source'
import type { ChangesSourceState } from '../app-source/changes-source'
import type { WorkspaceChangesState } from '../app-source/workspace-changes-source'
import type { HistoryState } from '../app-source/history-source'
import type { EditorTarget } from '../app-source/editor-source'
import type { RevertState } from '../app-source/revert-source'
import type {
  AttachmentDestination,
  AttachmentInput,
  AttachmentOrigin,
  AttachmentState,
  AttachmentTarget
} from '../app-source/attachment-source'

export type QuestionDraft = { step: number; answers: QuestionAnswer[] }

export type SessionControllerState = {
  snapshot?: Snapshot
  control?: SessionControl
  timeline?: SessionHistoryState
  historyRead?: { pending: boolean; error?: string }
  selected?: string
  draftProjectId: string | null
  workspaceDraft: { value: string; checked: boolean }
  drafts: Record<string, string>
  selectionPending: boolean
  configurePending: boolean
  sending: boolean
  error?: string
  conversation?: ConversationState
  mockWorkspaces?: MockWorkspaceState
  workControl?: WorkControlState
  changes?: ChangesSourceState
  workspaceChanges?: WorkspaceChangesState
  history?: HistoryState
  attachments?: AttachmentState
  revert?: RevertState
  providers?: ProviderState
  questionDrafts: Record<string, QuestionDraft>
}

/** Application-lifetime ordering and drafts, shared by real and mock sources. */
export class SessionController {
  private state: SessionControllerState = {
    draftProjectId: null,
    workspaceDraft: { value: '', checked: true },
    drafts: {},
    selectionPending: true,
    configurePending: false,
    sending: false,
    questionDrafts: {}
  }
  private closed = false
  private listeners = new Set<() => void>()
  private selectionQueue: Promise<void> = Promise.resolve()
  private selectionGeneration = 0
  private configureQueue: Promise<void> = Promise.resolve()
  private configureGeneration = 0
  private desiredSelection?: string
  private desiredProjectId: string | null = null
  private inFlightSelection?: { id?: string; removed: boolean }
  private knownProjects = new Set<string>()
  /** The Session of each question draft, so deletion can discard drafts of unselected Sessions. */
  private questionDraftSessions = new Map<string, string>()
  private stopConversation?: () => void
  private stopWorkspaces?: () => void
  private stopWorkControl?: () => void
  private stopChanges?: () => void
  private stopWorkspaceChanges?: () => void
  private stopHistory?: () => void
  private stopProviders?: () => void
  private stopAttachments?: () => void
  private stopRevert?: () => void
  private currentHistory?: SessionHistoryState
  private historyAnchor?: string
  private historyItemAnchor?: string
  private historyEntryAnchor?: string
  private awaitingHistorySnapshot = false
  private historyResyncs = 0
  readonly historyBudget = new HistoryCacheBudget()
  readonly historyReads = new HistoryReadPool()
  readonly connection: SessionConnection
  readonly source: SessionSource
  readonly platform: PlatformSource

  constructor(source: SessionSource, platform: PlatformSource) {
    this.source = source
    this.platform = platform
    this.connection = source.connect({
      snapshot: (snapshot) => {
        const replaceHistory =
          this.awaitingHistorySnapshot ||
          (this.state.snapshot !== undefined && this.state.snapshot.epoch !== snapshot.epoch)
        const current = new Set(snapshot.projects.map((project) => project.id))
        const removed =
          this.state.draftProjectId &&
          this.knownProjects.has(this.state.draftProjectId) &&
          !current.has(this.state.draftProjectId)
        if (removed) this.desiredProjectId = null
        this.knownProjects = current
        this.update({
          snapshot,
          ...this.conversationUpdate(snapshot),
          mockWorkspaces: this.source.mockWorkspaces?.read(),
          workControl: this.source.workControl?.read(),
          history: this.source.history?.read(),
          attachments: this.source.attachments?.read(),
          revert: this.source.revert?.read(),
          changes: this.source.changes?.read(),
          workspaceChanges: this.source.workspaceChanges?.read(),
          providers: this.source.providers?.read(),
          ...(removed ? { draftProjectId: null } : {}),
          ...(snapshot.setup && this.state.workspaceDraft.checked
            ? { workspaceDraft: { value: snapshot.setup.workspace, checked: true } }
            : {})
        })
        if (replaceHistory) {
          this.awaitingHistorySnapshot = false
          const selected = this.state.selected
          if (selected && !snapshot.sessions.some((session) => session.id === selected)) this.removed(selected)
          else if (selected) this.openHistory(true)
        }
      },
      event: (event) => {
        if (event.update.kind === 'sessionRemoved') this.removed(event.update.sessionId)
        else this.currentHistory?.event(event.sequence, event.update)
      },
      resync: () => {
        this.awaitingHistorySnapshot = true
        this.currentHistory?.disconnect()
        this.connection?.control?.(undefined)
        this.update({ control: undefined, ...this.conversationUpdate() })
      },
      error: this.setError
    })
    this.stopConversation = source.conversation?.subscribe(() => {
      this.update(this.conversationUpdate())
    })
    this.stopWorkspaces = source.mockWorkspaces?.subscribe(() =>
      this.update({ mockWorkspaces: source.mockWorkspaces?.read() })
    )
    this.stopWorkControl = source.workControl?.subscribe(() => this.update({ workControl: source.workControl?.read() }))
    this.stopChanges = source.changes?.subscribe(() => this.update({ changes: source.changes?.read() }))
    this.stopWorkspaceChanges = source.workspaceChanges?.subscribe(() =>
      this.update({ workspaceChanges: source.workspaceChanges?.read() })
    )
    this.stopHistory = source.history?.subscribe(() => this.update({ history: source.history?.read() }))
    this.stopProviders = source.providers?.subscribe(() => this.update({ providers: source.providers?.read() }))
    this.stopAttachments = source.attachments?.subscribe(() => this.update({ attachments: source.attachments?.read() }))
    this.stopRevert = source.revert?.subscribe(() => this.update({ revert: source.revert?.read() }))
    // A renderer start selects the draft; navigating/remounting a screen never reconnects.
    void this.select()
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
    // At most one frozen display and one replacement share the same budget.
    if (previous && previous !== this.state.timeline) previous.close()
    const changed = () => {
      if (this.closed || this.currentHistory !== view) return
      const control = view.control.read()
      if (
        control?.sequence !== this.state.control?.sequence ||
        control?.epoch !== this.state.control?.epoch ||
        control?.sessionId !== this.state.control?.sessionId
      )
        this.connection.control?.(control)
      if (!preparingAnchor && view.turns.windows().length && this.state.timeline !== view) {
        // Transfer exact ready immutable bodies after retiring the frozen owner.
        // Metadata is already current; mismatched revisions are never adopted.
        const old = this.state.timeline
        const candidates: { value: HistoryTextValue; sequence: number }[] = []
        for (const turn of view.turns.entries()) {
          const sequence = view.turns.sequenceFor(turn.id) ?? 0
          candidates.push({ value: turn.userMessage.text, sequence })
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
        this.state.timeline?.close()
        for (const candidate of ready)
          if (candidate.ready) view.ordinaryText.adoptReady(candidate.value, candidate.sequence, candidate.ready)
        this.update({ timeline: view, control, historyRead: undefined, ...this.conversationUpdate() })
      } else this.update({ control, ...this.conversationUpdate() })
    }
    const view = new SessionHistoryState(
      this.source.historyReader,
      snapshot.epoch,
      selected,
      this.historyBudget,
      this.historyReads,
      changed,
      () => {},
      (error) => {
        if (this.closed || this.currentHistory !== view) return
        if (
          preserve &&
          this.historyAnchor &&
          typeof error === 'object' &&
          error !== null &&
          'code' in error &&
          error.code === 'entityNotFound' &&
          'entityId' in error &&
          error.entityId === this.historyAnchor
        ) {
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
        if (preparingAnchor) this.update({ historyRead: { pending: false, error: message } })
        else this.setError(message)
        if (view.refreshing() && !this.awaitingHistorySnapshot && this.historyResyncs++ < 2)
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
      if (!view.turns.windows().length || view.refreshing() || this.state.historyRead?.error) return
      try {
        if (anchor?.turnId && anchor.itemId) {
          const turn = view.turns.entry(anchor.turnId)
          if (turn && turn.userMessage.id !== anchor.itemId && turn.finalAssistantMessage?.id !== anchor.itemId) {
            const items = view.items(turn.id, 'all')
            if (!(await items.request({ kind: 'around', anchorId: anchor.itemId }))) return
            const item = items.entry(anchor.itemId)
            if (
              item?.work?.changeCount &&
              !(await view
                .changes(turn.id, item.id)
                .request(anchor.entryId ? { kind: 'around', anchorId: anchor.entryId } : { kind: 'first' }))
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
  reloadHistory = () => {
    this.historyResyncs = 0
    this.openHistory(true)
  }
  private conversationUpdate(snapshot = this.state.snapshot) {
    const conversation = this.source.conversation?.read()
    const questionDrafts = Object.fromEntries(
      Object.entries(this.state.questionDrafts).filter(([id]) => {
        const question = conversation?.questions.find((q) => q.id === id)
        if (question) return question.status === 'pending' || question.uncertain
        // Only the selected Session's questions are loaded. An unloaded or
        // settled Request keeps its draft until its Session is deleted.
        const sessionId = this.questionDraftSessions.get(id)
        return !sessionId || !snapshot || snapshot.sessions.some((session) => session.id === sessionId)
      })
    )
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
  }
  setError = (error?: string) => this.update({ error })
  questionDraft = (request: QuestionRequest): QuestionDraft => {
    const draft = this.state.questionDrafts[request.id]
    if (draft && !request.submitting) return draft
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
    const sessionId = this.state.conversation?.questions.find((question) => question.id === id)?.sessionId
    if (sessionId && !this.closed) this.questionDraftSessions.set(id, sessionId)
    this.update({
      questionDrafts: { ...this.state.questionDrafts, [id]: draft }
    })
  }
  answerQuestion = async (request: QuestionRequest) => {
    const source = this.source.conversation
    if (this.closed || !source) return
    try {
      const receipt = await source.answer(request.id, this.questionDraft(request).answers, this.commandId())
      if (!receipt.accepted) this.setError(receipt.error ?? 'Answer rejected')
    } catch (error) {
      this.setError(String(error))
    }
  }
  cancelQuestion = async (id: string) => {
    const source = this.source.conversation
    const question = source?.read().questions.find((request) => request.id === id)
    if (this.closed || !source?.cancel || !question?.canCancel) return
    try {
      const receipt = await source.cancel(id, this.commandId())
      if (!receipt.accepted) this.setError(receipt.error ?? 'Cancellation rejected')
    } catch (error) {
      this.setError(String(error))
    }
  }
  commandId = () => this.source.commandId()
  setDraft = (value: string) => {
    this.update({ drafts: { ...this.state.drafts, [this.state.selected ?? '']: value } })
  }
  get attachmentTarget(): AttachmentTarget {
    return this.state.selected
      ? { kind: 'session', id: this.state.selected }
      : { kind: 'draft', id: this.state.draftProjectId ? `project:${this.state.draftProjectId}` : 'new' }
  }
  get draftAttachments() {
    return this.source.attachments?.draft(this.attachmentTarget) ?? []
  }
  get attachmentBlockReason(): string | undefined {
    const blocked = this.draftAttachments.filter((item) => item.status !== 'ready')
    if (!blocked.length) return undefined
    return blocked.some((item) => item.status === 'error')
      ? 'Retry or remove attachments that could not be prepared.'
      : 'Wait for attachments to finish preparing.'
  }
  get attachmentQueueReason(): string | undefined {
    return this.draftAttachments.length
      ? 'Attachments cannot be queued or sent as steering in the mock. Send them after the current work finishes, or remove them.'
      : undefined
  }
  intakeAttachments = (origin: AttachmentOrigin, inputs: AttachmentInput[], target = this.attachmentTarget) => {
    if (this.closed) return []
    if (attachmentTargetKey(target) !== attachmentTargetKey(this.attachmentTarget)) {
      this.setError('Attachment target changed. Choose files again.')
      return []
    }
    return this.source.attachments?.intake(target, origin, inputs) ?? []
  }
  removeAttachment = (id: string) => {
    if (!this.closed) this.source.attachments?.remove(this.attachmentTarget, id)
  }
  retryAttachment = (id: string) => {
    if (!this.closed) this.source.attachments?.retry(this.attachmentTarget, id)
  }
  savedAttachments = (destination: AttachmentDestination) => this.source.attachments?.savedForMessage(destination) ?? []
  openEditor = (target: EditorTarget) => {
    const { selected, selectionPending } = this.state
    if (!this.closed && !selectionPending && selected) this.source.editor?.open(selected, target)
  }
  retryEditor = () => {
    const { selected, selectionPending } = this.state
    if (!this.closed && !selectionPending && selected) this.source.editor?.retry(selected)
  }
  editWorkspace = (value: string) => {
    this.desiredProjectId = null
    this.update({ draftProjectId: null, workspaceDraft: { value, checked: false } })
  }

  private removed(id: string) {
    this.source.editor?.remove(id)
    if (id in this.state.drafts) {
      const drafts = { ...this.state.drafts }
      delete drafts[id]
      this.update({ drafts })
    }
    if (this.inFlightSelection?.id === id) this.inFlightSelection.removed = true
    if (this.desiredSelection === id) {
      const invalidated = ++this.selectionGeneration
      this.desiredSelection = undefined
      this.update({ selected: undefined })
      this.clearHistory()
      void this.connection.select()
      if (this.state.selectionPending) {
        this.selectionQueue = this.selectionQueue.finally(() => {
          if (this.selectionGeneration === invalidated) this.update({ selectionPending: false })
        })
      }
    } else if (this.state.selected === id) {
      this.update({ selected: undefined })
      this.clearHistory()
    }
  }

  select = (id?: string): Promise<void> => {
    if (this.closed) return Promise.resolve()
    if (id !== this.state.selected) this.source.revert?.cancel()
    this.desiredSelection = id
    this.update({ selectionPending: true })
    const generation = ++this.selectionGeneration
    this.selectionQueue = this.selectionQueue
      .catch(() => {})
      .then(async () => {
        if (this.closed) return
        const flight = { id, removed: false }
        this.inFlightSelection = flight
        try {
          const receipt = await this.source.submit({
            kind: 'selectSession',
            commandId: this.commandId(),
            sessionId: id ?? null
          })
          if (this.closed || flight.removed) return
          if (!receipt.accepted) {
            if (generation === this.selectionGeneration) this.setError(receipt.error ?? 'Selection was rejected')
            return
          }
          this.update({ selected: id, ...(generation === this.selectionGeneration ? { error: undefined } : {}) })
          await this.connection.select(id)
          this.historyResyncs = 0
          this.awaitingHistorySnapshot = false
          this.openHistory()
        } finally {
          if (this.inFlightSelection === flight) this.inFlightSelection = undefined
        }
      })
      .catch((error: unknown) => {
        if (generation === this.selectionGeneration) this.setError(String(error))
      })
      .finally(() => {
        if (generation === this.selectionGeneration) this.update({ selectionPending: false })
      })
    return this.selectionQueue
  }

  action = async (command: Command) => {
    try {
      const receipt = await this.source.submit(command)
      this.setError(receipt.accepted ? undefined : (receipt.error ?? 'Action was rejected'))
      return receipt.accepted
    } catch (error) {
      this.setError(String(error))
      return false
    }
  }
  previewRevert = (turnId: string) => {
    if (!this.closed && !this.state.selectionPending && !this.state.sending && this.state.selected)
      this.source.revert?.preview(this.state.selected, turnId)
  }
  cancelRevert = () => {
    if (!this.closed) this.source.revert?.cancel()
  }
  confirmRevert = () => {
    if (!this.closed && !this.state.selectionPending && !this.state.sending) this.source.revert?.confirm()
  }
  dismissRevert = () => {
    if (!this.closed) this.source.revert?.dismiss()
  }

  get restartContinuation(): RestartContinuation | undefined {
    const { selected, selectionPending, snapshot, control, history } = this.state
    if (!selected || selectionPending || !snapshot || snapshot.storage?.error || snapshot.runtimeRecoveryError)
      return undefined
    if (control?.sessionId === selected && control.restartContinuation) {
      const offer = control.restartContinuation
      return control.latestTurn?.id === offer.turnId &&
        control.latestTurn.status === 'interrupted' &&
        !control.runtimePresent
        ? offer
        : undefined
    }
    const simulated = history?.sessions[selected]?.recovery
    return simulated ? { ...simulated, sessionId: selected, autoContinueAt: simulated.autoContinueAt } : undefined
  }

  continueRestart = (sessionId: string, turnId: string) => {
    const offer = this.restartContinuation
    if (this.closed || offer?.sessionId !== sessionId || offer.turnId !== turnId || !offer.canContinue || this.block)
      return
    if (this.source.history) {
      const history = this.source.history
      return this.workAction(() => history.continue(sessionId, this.commandId()))
    }
    return this.action({ kind: 'continueInterruptedTurn', commandId: this.commandId(), sessionId, turnId })
  }

  cancelRestart = (sessionId: string, turnId: string) => {
    const offer = this.restartContinuation
    if (this.closed || offer?.sessionId !== sessionId || offer.turnId !== turnId || offer.autoContinueAt === undefined)
      return
    if (this.source.history) {
      const history = this.source.history
      return this.workAction(() => history.cancelContinuation(sessionId, this.commandId()))
    }
    return this.action({ kind: 'cancelRestartContinuation', commandId: this.commandId(), sessionId, turnId })
  }

  get block(): ComposerBlock | undefined {
    const { snapshot, control, selected, selectionPending, configurePending, sending, workspaceDraft } = this.state
    const setup = snapshot?.setup
    const providers = this.source.providers?.read()
    const instanceId = selected ? control?.summary.providerInstance : providers?.selectedId
    const instance = providers?.instances.find((entry) => entry.id === instanceId)
    const provider = instance?.provider ?? control?.summary.provider ?? setup?.provider ?? 'Codex'
    const turn = control?.latestTurn
    const reason = selected
      ? snapshot?.sessions.find((row) => row.id === selected)?.continuationUnavailableReason
      : undefined
    if (!snapshot) return { kind: 'connecting' }
    if (snapshot.storage?.error) return { kind: 'history-unavailable' }
    if (snapshot.runtimeRecoveryError)
      return { kind: 'engine', reason: snapshot.runtimeRecoveryError, continuable: true }
    if (selectionPending) return { kind: 'switching' }
    if (configurePending) return { kind: 'updating-target' }
    if (sending) return { kind: 'sending' }
    if (selected && !control) return { kind: 'loading-session' }
    const workspaceReason = !selected
      ? this.source.mockWorkspaces?.workspaceUnavailableReason(workspaceDraft.value)
      : undefined
    if (workspaceReason) return { kind: 'engine', reason: workspaceReason, continuable: true }
    if (selected && reason) return { kind: 'engine', reason, continuable: false }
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
    if (turn?.status === 'working' || turn?.status === 'stopping' || control?.runtimePresent)
      return { kind: 'turn-working' }
    const managedTarget =
      !this.state.draftProjectId && workspaceDraft.value === this.source.workspaces?.managedWorkspace
    if (!selected && setup && !workspaceDraft.value && !managedTarget) return { kind: 'no-target' }
    if (!selected && setup && (!setup.selection || setup.checking || setup.error))
      return { kind: 'setup-incomplete', provider }
    if (!selected && setup && !workspaceDraft.checked) return { kind: 'target-unchecked', provider }
    return undefined
  }

  send = async (mode: 'send' | 'queue' | 'steer' = 'send', expectedTurnId = this.state.control?.latestTurn?.id) => {
    if (this.closed) return
    if (mode !== 'send' && (!this.state.selected || !this.source.workControl)) {
      this.setError('Work control is unavailable for this Session.')
      return
    }
    if (mode === 'steer' && (!this.source.workControl?.steer || !expectedTurnId)) {
      this.setError('Steering is unavailable for this Session.')
      return
    }
    if (this.block && !(this.block.kind === 'turn-working' && mode !== 'send' && this.source.workControl)) return
    const { selected, drafts } = this.state
    const key = selected ?? ''
    const text = drafts[key] ?? ''
    const target = this.attachmentTarget
    const draft = selected
      ? undefined
      : { workspace: this.state.workspaceDraft.value, projectId: this.state.draftProjectId }
    const attachments = this.source.attachments?.draft(target) ?? []
    if (mode !== 'send' && attachments.length) {
      this.setError(this.attachmentQueueReason)
      return
    }
    if (!text.trim() && !attachments.length) return
    // A pending send must not race a preview of the old history.
    if (this.state.revert?.operation?.phase === 'inspect') this.source.revert?.cancel()
    if (this.state.revert?.operation?.phase === 'backing-up' || this.state.revert?.operation?.phase === 'restoring') {
      this.setError('Simulated Revert is in progress.')
      return
    }
    let snapshotId: string | undefined
    if (attachments.length) {
      if (!this.source.submitWithAttachments || !this.source.attachments) {
        this.setError('Attachments are unavailable for this Session.')
        return
      }
      const admission = this.source.attachments.admit(target)
      if (!admission.ready) {
        this.setError(admission.reason)
        return
      }
      snapshotId = admission.snapshot.id
    }
    const selectionGeneration = this.selectionGeneration
    this.update({ sending: true, error: undefined })
    try {
      let receipt: CommandReceipt
      if (selected && mode !== 'send' && this.source.workControl) {
        receipt = await (mode === 'steer'
          ? this.source.workControl.steer!(selected, text, this.commandId(), expectedTurnId!)
          : this.source.workControl.enqueue(selected, text, this.commandId()))
      } else {
        const message = selected
          ? ({ kind: 'sendMessage', commandId: this.commandId(), sessionId: selected, text } as const)
          : ({ kind: 'startSession', commandId: this.commandId(), text } as const)
        receipt = snapshotId
          ? await this.source.submitWithAttachments!(message, snapshotId, draft)
          : await this.source.submit(message)
      }
      if (!receipt.accepted) {
        if (snapshotId) this.source.attachments?.settleSend(snapshotId, { accepted: false })
        this.setError(receipt.error ?? 'Message was rejected')
      } else {
        const current = this.state.drafts
        if (key in current)
          this.update({ drafts: { ...current, [key]: current[key] === text ? '' : (current[key] ?? '') } })
        if (!selected && receipt.sessionId) {
          // A late first-message receipt must not take navigation back from the user.
          void this.select(selectionGeneration === this.selectionGeneration ? receipt.sessionId : this.desiredSelection)
        }
      }
    } catch (error) {
      if (snapshotId) this.source.attachments?.settleSend(snapshotId, { accepted: false })
      this.setError(String(error))
    } finally {
      this.update({ sending: false })
    }
  }

  workAction = async (action: () => Promise<CommandReceipt>) => {
    if (this.closed) return
    try {
      const receipt = await action()
      this.setError(receipt.accepted ? undefined : (receipt.error ?? 'Work control rejected'))
    } catch (error) {
      this.setError(String(error))
    }
  }
  configureWork = (patch: Partial<WorkOptions>) => {
    const id = this.state.selected
    const source = this.source.workControl
    if (id && source?.configure) return this.workAction(() => source.configure!(id, patch, this.commandId()))
  }
  stop = async () => {
    const session = this.state.control?.summary
    const turn = this.state.control?.latestTurn
    if (session && turn?.status === 'working')
      await this.action({ kind: 'interrupt', commandId: this.commandId(), sessionId: session.id, turnId: turn.id })
  }

  configure = (
    model: string | null = null,
    effort: string | null = null,
    path = this.state.workspaceDraft.value,
    projectId = this.state.draftProjectId
  ) => {
    const generation = ++this.configureGeneration
    this.update({ configurePending: true })
    this.configureQueue = this.configureQueue
      .catch(() => {})
      .then(async () => {
        if (this.closed) return
        const receipt = await this.source.submit({
          kind: 'configure',
          commandId: this.commandId(),
          workspace: path,
          projectId,
          model,
          effort
        })
        if (generation !== this.configureGeneration) return
        this.setError(receipt.accepted ? undefined : (receipt.error ?? 'Setup was rejected'))
        if (receipt.accepted)
          this.update({
            workspaceDraft: {
              ...this.state.workspaceDraft,
              checked: this.state.workspaceDraft.value === path && this.desiredProjectId === projectId
            }
          })
      })
      .catch((error: unknown) => {
        if (generation === this.configureGeneration) this.setError(String(error))
      })
      .finally(() => {
        if (generation === this.configureGeneration) this.update({ configurePending: false })
      })
    return this.configureQueue
  }

  openDraft = async (project?: Project) => {
    const pending = this.select()
    const generation = this.selectionGeneration
    await pending
    if (generation !== this.selectionGeneration || this.state.selected !== undefined) return
    if (project) await this.chooseTarget(project.root, project.id)
    else if (this.source.workspaces && !this.source.workspaces.fixtureFolder) {
      const { draftProjectId, workspaceDraft, snapshot, configurePending } = this.state
      const workspace = this.source.workspaces.managedWorkspace
      if (
        draftProjectId ||
        !workspaceDraft.checked ||
        workspaceDraft.value !== workspace ||
        configurePending ||
        snapshot?.setup?.error
      )
        await this.chooseTarget(workspace, null)
    }
  }
  chooseTarget = async (path: string, projectId: string | null) => {
    this.desiredProjectId = projectId
    this.update({ draftProjectId: projectId, workspaceDraft: { value: path, checked: false } })
    await this.configure(null, null, path, projectId)
  }
  chooseFolder = async () => {
    try {
      const path = await this.platform.chooseWorkspace()
      if (path) await this.chooseTarget(path, null)
    } catch (error) {
      this.setError(String(error))
    }
  }
  addProject = async () => {
    try {
      const path = await this.platform.chooseWorkspace()
      if (!path) return
      const receipt = await this.source.submit({ kind: 'addProject', commandId: this.commandId(), folder: path })
      if (!receipt.accepted || !receipt.projectId) {
        this.setError(receipt.error ?? 'Project could not be added')
        return
      }
      await this.chooseTarget(path, receipt.projectId)
    } catch (error) {
      this.setError(String(error))
    }
  }
  answer = async (requestId: string, optionId: string) => {
    const session = this.state.control?.summary
    if (session)
      await this.action({
        kind: 'answerRequest',
        commandId: this.commandId(),
        sessionId: session.id,
        requestId,
        optionId
      })
  }
  quit = async () => {
    try {
      await this.platform.quit()
    } catch (error) {
      this.setError(String(error))
    }
  }
  close() {
    // Teardown releases history and sources without publishing to listeners.
    this.closed = true
    this.clearHistory()
    this.source.revert?.cancel()
    this.stopRevert?.()
    this.stopAttachments?.()
    this.stopProviders?.()
    this.stopChanges?.()
    this.stopWorkspaceChanges?.()
    this.stopHistory?.()
    this.stopWorkControl?.()
    this.stopWorkspaces?.()
    this.stopConversation?.()
    this.selectionGeneration++
    this.configureGeneration++
    this.connection.close()
    this.listeners.clear()
  }
}
