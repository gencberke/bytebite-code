import { attachmentTargetKey } from '../app-source/attachment-source.ts'
import type { Command, Project, SessionDetail, Snapshot } from '../generated/contracts'
import type { PlatformSource } from '../app-source/platform-source'
import type { SessionConnection, SessionSource } from '../app-source/session-source'
import type { ComposerBlock } from '../components/composer/composer-availability'
import type { ConversationState, QuestionAnswer, QuestionRequest } from '../app-source/conversation-source'
import type { WorkspaceState } from '../app-source/workspace-source'
import type { WorkControlState, WorkOptions } from '../app-source/work-control-source'
import type { CommandReceipt } from '../generated/contracts'
import type { ProviderState } from '../app-source/provider-source'
import type { ChangesSourceState } from '../app-source/changes-source'
import type { SettingsState } from '../app-source/settings-source'
import type { DiagnosticsState } from '../app-source/diagnostics-source'
import type { HistoryState } from '../app-source/history-source'
import type { RevertState } from '../app-source/revert-source'
import type {
  AttachmentDestination,
  AttachmentInput,
  AttachmentOrigin,
  AttachmentState,
  AttachmentTarget,
  EditorTarget
} from '../app-source/attachment-source'

export type QuestionDraft = { step: number; answers: QuestionAnswer[] }

export type SessionControllerState = {
  snapshot?: Snapshot
  detail?: SessionDetail
  selected?: string
  draftProjectId: string | null
  workspaceDraft: { value: string; checked: boolean }
  drafts: Record<string, string>
  selectionPending: boolean
  configurePending: boolean
  sending: boolean
  error?: string
  conversation?: ConversationState
  workspaces?: WorkspaceState
  workControl?: WorkControlState
  changes?: ChangesSourceState
  settings?: SettingsState
  diagnostics?: DiagnosticsState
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
  private stopConversation?: () => void
  private stopWorkspaces?: () => void
  private stopWorkControl?: () => void
  private stopChanges?: () => void
  private stopSettings?: () => void
  private stopDiagnostics?: () => void
  private stopHistory?: () => void
  private stopProviders?: () => void
  private stopAttachments?: () => void
  private stopRevert?: () => void
  readonly connection: SessionConnection
  readonly source: SessionSource
  readonly platform: PlatformSource

  constructor(source: SessionSource, platform: PlatformSource) {
    this.source = source
    this.platform = platform
    this.connection = source.connect({
      snapshot: (snapshot) => {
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
          workspaces: this.source.workspaces?.read(),
          workControl: this.source.workControl?.read(),
          history: this.source.history?.read(),
          attachments: this.source.attachments?.read(),
          revert: this.source.revert?.read(),
          settings: this.source.settings?.read(),
          diagnostics: this.source.diagnostics?.read(),
          changes: this.source.changes?.read(),
          providers: this.source.providers?.read(),
          ...(removed ? { draftProjectId: null } : {}),
          ...(snapshot.setup && this.state.workspaceDraft.checked
            ? { workspaceDraft: { value: snapshot.setup.workspace, checked: true } }
            : {})
        })
      },
      detail: (detail) => this.update({ detail, ...this.conversationUpdate() }),
      error: this.setError,
      removed: (id) => this.removed(id)
    })
    this.stopConversation = source.conversation?.subscribe(() => {
      this.update(this.conversationUpdate())
    })
    this.stopWorkspaces = source.workspaces?.subscribe(() => this.update({ workspaces: source.workspaces?.read() }))
    this.stopWorkControl = source.workControl?.subscribe(() => this.update({ workControl: source.workControl?.read() }))
    this.stopChanges = source.changes?.subscribe(() => this.update({ changes: source.changes?.read() }))
    this.stopSettings = source.settings?.subscribe(() => this.update({ settings: source.settings?.read() }))
    this.stopDiagnostics = source.diagnostics?.subscribe(() => this.update({ diagnostics: source.diagnostics?.read() }))
    this.stopHistory = source.history?.subscribe(() => this.update({ history: source.history?.read() }))
    this.stopProviders = source.providers?.subscribe(() => this.update({ providers: source.providers?.read() }))
    this.stopAttachments = source.attachments?.subscribe(() => this.update({ attachments: source.attachments?.read() }))
    this.stopRevert = source.revert?.subscribe(() => this.update({ revert: source.revert?.read() }))
    // A renderer start selects the draft; navigating/remounting a screen never reconnects.
    void this.select()
  }

  read = () => this.state
  private conversationUpdate(snapshot = this.state.snapshot) {
    const conversation = this.source.conversation?.read()
    const questionDrafts = Object.fromEntries(
      Object.entries(this.state.questionDrafts).filter(([id]) => {
        const question = conversation?.questions.find((q) => q.id === id)
        if (question) return question.status === 'pending' || question.uncertain
        // An unloaded Session is not evidence that its Request has ended.
        const previous = this.state.conversation?.questions.find((q) => q.id === id)
        return !previous || !snapshot || snapshot.sessions.some((session) => session.id === previous.sessionId)
      })
    )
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
  setQuestionDraft = (id: string, draft: QuestionDraft) =>
    this.update({
      questionDrafts: { ...this.state.questionDrafts, [id]: draft }
    })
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
    const source = this.source.attachments
    if (this.closed || !source) return
    const { selected, detail } = this.state
    const workspace = selected && detail?.session.id === selected ? detail.session.workspace : undefined
    const error = !workspace?.trim()
      ? 'Open a Session with a workspace before opening a file.'
      : !target.path?.trim()
        ? 'The file target is invalid.'
        : undefined
    if (error) {
      source.reportEditorError(target, error)
      return
    }
    const absolute = target.path.startsWith('/') || /^[a-z]:[\\/]/i.test(target.path) || target.path.startsWith('\\\\')
    source.openEditor({
      ...target,
      path: absolute ? target.path : `${workspace!.replace(/[\\/]+$/, '')}/${target.path}`
    })
  }
  retryEditor = () => {
    const target = this.source.attachments?.read().editor.attempt?.target
    if (!this.closed && target) this.openEditor(target)
  }
  editWorkspace = (value: string) => {
    this.desiredProjectId = null
    this.update({ draftProjectId: null, workspaceDraft: { value, checked: false } })
  }

  private removed(id: string) {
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
      void this.connection.select()
      if (this.state.selectionPending) {
        this.selectionQueue = this.selectionQueue.finally(() => {
          if (this.selectionGeneration === invalidated) this.update({ selectionPending: false })
        })
      }
    } else if (this.state.selected === id) this.update({ selected: undefined })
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
          void this.connection.select(id)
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

  get block(): ComposerBlock | undefined {
    const { snapshot, detail, selected, selectionPending, configurePending, sending, workspaceDraft } = this.state
    const setup = snapshot?.setup
    const instanceId = selected ? detail?.session.providerInstance : this.state.providers?.selectedId
    const instance = this.state.providers?.instances.find((entry) => entry.id === instanceId)
    const provider = instance?.provider ?? detail?.session.provider ?? setup?.provider ?? 'Codex'
    const turn = detail?.session.turns.at(-1)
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
    if (
      this.source.providers
        ? instance?.status === 'untested' && instance.acknowledgedVersion !== instance.version
        : setup?.untestedVersion && setup.acknowledgedVersion !== setup.untestedVersion
    )
      return { kind: 'version-unacknowledged', provider }
    if (selected && !detail?.session) return { kind: 'loading-session' }
    const workspaceReason = !selected
      ? this.source.workspaces?.workspaceUnavailableReason(workspaceDraft.value)
      : undefined
    if (workspaceReason) return { kind: 'engine', reason: workspaceReason, continuable: true }
    if (selected && reason) return { kind: 'engine', reason, continuable: false }
    if (turn?.status === 'working' || turn?.status === 'stopping') return { kind: 'turn-working' }
    if (!selected && setup && !workspaceDraft.value) return { kind: 'no-target' }
    if (!selected && setup && (!setup.selection || setup.checking || setup.error))
      return { kind: 'setup-incomplete', provider }
    if (!selected && setup && !workspaceDraft.checked) return { kind: 'target-unchecked', provider }
    return undefined
  }

  send = async (mode: 'send' | 'queue' | 'steer' = 'send') => {
    if (this.closed) return
    if (mode !== 'send' && (!this.state.selected || !this.source.workControl)) {
      this.setError('Work control is unavailable for this Session.')
      return
    }
    if (mode === 'steer' && !this.source.workControl?.steer) {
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
          ? this.source.workControl.steer!(selected, text, this.commandId())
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
    if (id && source?.configure) void this.workAction(() => source.configure!(id, patch, this.commandId()))
  }
  stop = async () => {
    const session = this.state.detail?.session
    const turn = session?.turns.at(-1)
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
    else if (this.source.workspaces?.managedLaunch)
      await this.chooseTarget(this.source.workspaces.managedWorkspace, null)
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
    const session = this.state.detail?.session
    if (session)
      await this.action({
        kind: 'answerRequest',
        commandId: this.commandId(),
        sessionId: session.id,
        requestId,
        optionId
      })
  }
  acknowledgeVersion = async () => {
    const id = this.state.selected ? this.state.detail?.session.providerInstance : this.state.providers?.selectedId
    const instance = this.state.providers?.instances.find((entry) => entry.id === id)
    if (this.source.providers) {
      if (instance?.version)
        await this.workAction(() =>
          this.source.providers!.acknowledge(instance.id, instance.version!, this.commandId())
        )
      return
    }
    const version = this.state.snapshot?.setup?.untestedVersion
    if (version)
      await this.action({
        kind: 'acknowledgeVersion',
        commandId: this.commandId(),
        providerInstance: 'default',
        version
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
    this.source.revert?.cancel()
    this.stopRevert?.()
    this.stopAttachments?.()
    this.stopProviders?.()
    this.stopChanges?.()
    this.stopSettings?.()
    this.stopDiagnostics?.()
    this.stopHistory?.()
    this.stopWorkControl?.()
    this.stopWorkspaces?.()
    this.stopConversation?.()
    this.closed = true
    this.selectionGeneration++
    this.configureGeneration++
    this.connection.close()
    this.listeners.clear()
  }
}
