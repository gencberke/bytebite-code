import type {
  ApprovalRequest,
  Command,
  CommandReceipt,
  ContentField,
  DraftState,
  EngineEvent,
  EngineUpdate,
  Item,
  ModelInfo,
  ModelSelection,
  Project,
  Session,
  SessionSummary,
  Snapshot,
  Turn
} from '../generated/contracts'
import { answer, interimReply, prompt, reasoning } from '../components/session-timeline/timeline-samples.ts'
import { describedCommandApproval } from '../components/session-requests/request-samples.ts'
import { MockClock } from './mock-clock.ts'
import { createMockHistoryReader } from './history-reader.ts'
import type { QuestionRequest as MockQuestion } from '../app-source/conversation-source'
import { MockConversation } from './mock-conversation.ts'
import { MockWorkspaces } from './mock-workspaces.ts'
import { MockWorkControl } from './mock-work-control.ts'
import { MockChanges } from './mock-changes.ts'
import { MockHistory } from './mock-history.ts'
import { MockProviders } from './mock-providers.ts'
import { MockSettings } from './mock-settings.ts'
import { MockDiagnostics } from './mock-diagnostics.ts'
import { MockAttachments } from './mock-attachments.ts'
import { MockEditors } from './mock-editors.ts'
import { MockRevert } from './mock-revert.ts'
import { mockAttachmentChoices } from './attachment-samples.ts'
import type { AttachmentDraftContext, SessionMessageCommand } from '../app-source/session-source'
import type { TitleModelSelection } from '../app-source/settings-source'
import type { WorkOptions } from '../app-source/work-control-source'

/** The mock world's write input: whole Turns, Items and requests, projected before publishing. */
type MockWrite =
  | Exclude<EngineUpdate, { kind: 'turnChanged' | 'itemChanged' | 'requestChanged' | 'contentAppended' }>
  | { kind: 'turnChanged'; sessionId: string; turn: Turn }
  | { kind: 'itemChanged'; sessionId: string; item: Item }
  | { kind: 'requestChanged'; sessionId: string; request: ApprovalRequest }
  | {
      kind: 'contentAppended'
      sessionId: string
      itemId: string
      field: ContentField
      fragment: string
      trimStartBytes: number
    }

export type PilotStage = 'launch' | 'working' | 'approval' | 'question' | 'finalizing' | 'settled'
export type MockProfile = 'ready' | 'unavailable' | 'failure'
export type MockScenario = 'pilot' | 'm1'
const selection = { provider: 'Codex', model: 'gpt-6-luna', effort: 'medium' }

/** One connected world. Nothing in this module can reach the host or filesystem. */
export class MockWorld {
  readonly clock = new MockClock()
  readonly sessions = new Map<string, Session>()
  readonly projects = new Map<string, Project>()
  readonly conversation?: MockConversation
  readonly workspaces?: MockWorkspaces
  readonly workControl?: MockWorkControl
  readonly changes?: MockChanges
  readonly history?: MockHistory
  readonly providers?: MockProviders
  readonly settings?: MockSettings
  readonly diagnostics?: MockDiagnostics
  readonly attachments?: MockAttachments
  readonly editors?: MockEditors
  readonly revert?: MockRevert
  recoveryProfile: 'ready' | 'storage-failure' | 'runtime-loss' | 'read-only' | 'provider-unavailable' = 'ready'
  private listeners = new Set<(events: EngineEvent[]) => void>()
  private historyInvalidationListeners = new Set<(sessionId: string) => void>()
  private readonly projection = createMockHistoryReader(this).project
  private readonly publishedQuestions = new WeakSet<MockQuestion>()
  private sequence = 0
  private epochRevision = 0
  private setupGeneration = 0
  private setupPending = false
  private setupProviderIdentity?: string
  private closedWindowStopsWork = false
  private titleCatalog = new Map<string, { identity: string; models: ModelInfo[] }>()
  private nextId = 0
  private selected?: string
  private receipts = new Map<string, CommandReceipt>()
  setup: DraftState
  stage: PilotStage = 'launch'

  readonly runId: number
  profile: MockProfile
  constructor(runId: number, profile: MockProfile = 'ready', scenario: MockScenario = 'pilot') {
    this.runId = runId
    this.profile = profile
    if (scenario === 'm1')
      this.conversation = new MockConversation({
        clock: this.clock,
        id: this.id,
        working: (sessionId, turnId) => !!this.working(sessionId, turnId),
        changed: (sessionId) => {
          const session = this.sessions.get(sessionId)
          if (session) {
            session.unread = this.selected !== sessionId
            this.publish([this.changed(session)])
          }
        },
        settle: (sessionId, turnId) =>
          this.settle(sessionId, turnId, this.profile === 'failure' ? 'failed' : 'completed')
      })
    this.projects.set('ledger', {
      id: 'ledger',
      name: 'Ledger API',
      root: '/mock/ledger-api',
      pinned: false,
      position: 0
    })
    this.setup = {
      workModeRevision: 'mock-draft',
      workModes: null,
      providerInstance: 'default',
      projectId: null,
      workspace: '/mock/workspaces/new-session',
      provider: 'Codex',
      checking: false,
      selection,
      runtimeMode: 'Workspace write · Ask on request',
      availability: {
        executable: 'Mock Codex',
        version: '0.167.0',
        compatibility: { status: 'supported' },
        models: [
          {
            id: 'gpt-6-luna',
            label: 'GPT-6 Luna',
            efforts: ['low', 'medium', 'high'],
            defaultEffort: 'medium',
            isDefault: true
          }
        ]
      },
      error: profile === 'unavailable' ? 'Codex is unavailable in this scenario. Retry the check.' : null
    }
    if (scenario === 'm1') {
      this.editors = new MockEditors(this.clock, (sessionId) => this.sessions.get(sessionId)?.workspace)
      this.attachments = new MockAttachments({ clock: this.clock, id: this.id, choices: mockAttachmentChoices })
      this.providers = new MockProviders({
        clock: this.clock,
        id: this.id,
        sessions: this.sessions,
        changed: () => this.providerChanged()
      })
      this.setupProviderIdentity = this.providerIdentity()
      this.setup = this.providerSetup(this.setup)
      this.rememberTitleModels()
      this.settings = new MockSettings({
        clock: this.clock,
        validateTitle: (selection) => this.titleIdentityReason(selection),
        onCommitted: (values) => {
          this.history?.setAutoContinue(values.autoContinue)
          this.editors?.setPreference(values.editor)
          if (this.closedWindowStopsWork) this.cancelRecoveryCountdowns()
        }
      })
      this.diagnostics = new MockDiagnostics(this.clock)
    }
    if (scenario === 'm1')
      this.workspaces = new MockWorkspaces({
        clock: this.clock,
        id: this.id,
        sessions: this.sessions,
        projects: this.projects,
        titleSelection: () => this.settings?.read().committed.titleModel ?? undefined,
        titleUnavailableReason: (selection) => this.titleUnavailableReason(selection),
        changed: (sessionIds, projectIds = []) =>
          this.publish([
            ...projectIds.flatMap((id) => {
              const project = this.projects.get(id)
              return project ? [{ kind: 'projectChanged' as const, project }] : []
            }),
            ...sessionIds.flatMap((id) => {
              const session = this.sessions.get(id)
              return session ? [this.changed(session)] : []
            }),
            { kind: 'draftChanged', draft: this.setup }
          ])
      })
    if (scenario === 'm1')
      this.workControl = new MockWorkControl({
        clock: this.clock,
        id: this.id,
        sessions: this.sessions,
        unavailableReason: (id) => this.workUnavailable(id),
        selectionReason: (id, choice) => this.providerSelectionReason(id, choice),
        canSteer: (id) => {
          const session = this.sessions.get(id)
          return !!this.providers?.read().instances.find((instance) => instance.id === session?.providerInstance)
            ?.capabilities.steer
        },
        start: (id, text, options) => {
          const session = this.sessions.get(id)
          if (
            !session ||
            this.workUnavailable(id) ||
            this.providerSelectionReason(id, options.selection) ||
            [...this.sessions.values()].some(
              (other) =>
                other.workspace === session.workspace &&
                other.turns.some((turn) => turn.status === 'working' || turn.status === 'stopping')
            )
          )
            return false
          this.addTurn(id, text, false, options)
          return true
        }
      })
    if (scenario === 'm1')
      this.history = new MockHistory({
        clock: this.clock,
        sessions: this.sessions,
        unavailableReason: (id) => this.workUnavailable(id),
        startContinuation: (id, interruptedTurnId) => {
          const session = this.sessions.get(id)
          const latest = session?.turns.at(-1)
          if (
            !session ||
            latest?.id !== interruptedTurnId ||
            latest.status !== 'interrupted' ||
            this.providerSelectionReason(id, latest.modelSelection) ||
            [...this.sessions.values()].some(
              (other) =>
                other.workspace === session.workspace &&
                other.turns.some((turn) => turn.status === 'working' || turn.status === 'stopping')
            ) ||
            this.summary(session).continuationUnavailableReason
          )
            return false
          const mode = latest.runtimeMode.toLowerCase()
          this.addTurn(id, 'Continue the interrupted work', false, {
            selection: { ...latest.modelSelection },
            runtimeMode: mode.includes('read')
              ? 'read-only'
              : mode.includes('full')
                ? 'full-access'
                : 'workspace-write',
            interactionMode: mode.includes('plan') ? 'plan' : 'default'
          })
          return true
        }
      })
    if (scenario === 'm1') this.history?.setAutoContinue(this.settings!.read().committed.autoContinue)
    if (scenario === 'm1') this.changes = new MockChanges({ clock: this.clock, sessions: this.sessions })
    if (scenario === 'm1')
      this.revert = new MockRevert({
        clock: this.clock,
        sessions: this.sessions,
        changes: this.changes!,
        workControl: this.workControl!,
        workspaces: this.workspaces!,
        selected: () => this.selected,
        unavailableReason: (session) =>
          this.recoveryUnavailableReason() ?? this.summary(session).continuationUnavailableReason ?? undefined,
        restore: (sessionId, turnId) => this.restoreTurn(sessionId, turnId)
      })
    const saved = this.createSession('Inspect the project notes', '/mock/ledger-api', 'ledger')
    this.addTurn(saved.id, 'Inspect the project notes', true)
    if (this.history)
      for (let index = 2; index <= 7; index++)
        this.addTurn(saved.id, `Review note ${index}: saved project history`, true)
    this.history?.initialize(saved.id)
    this.sessions.set(saved.id, { ...this.sessions.get(saved.id)!, title: 'Project notes', unread: false })
    this.workControl?.started(saved.id)
  }

  id = () => `mock-${this.runId}-${++this.nextId}`
  listen(listener: (events: EngineEvent[]) => void) {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  listenHistoryInvalidation(listener: (sessionId: string) => void) {
    this.historyInvalidationListeners.add(listener)
    return () => this.historyInvalidationListeners.delete(listener)
  }
  private providerIdentity() {
    const state = this.providers?.read()
    const instance = state?.instances.find((entry) => entry.id === state.selectedId)
    return instance
      ? JSON.stringify([instance.id, instance.provider, instance.command, instance.configDirectory])
      : state?.selectedId
  }
  private rememberTitleModels() {
    const instances = this.providers?.read().instances ?? []
    for (const id of this.titleCatalog.keys())
      if (!instances.some((instance) => instance.id === id)) this.titleCatalog.delete(id)
    for (const instance of instances) {
      const identity = JSON.stringify([instance.id, instance.provider, instance.command, instance.configDirectory])
      if (this.titleCatalog.get(instance.id)?.identity !== identity) this.titleCatalog.delete(instance.id)
      if (instance.models.length && !instance.catalogStale)
        this.titleCatalog.set(instance.id, { identity, models: structuredClone(instance.models) })
    }
  }
  private titleIdentityReason(selection: TitleModelSelection) {
    const instance = this.providers?.read().instances.find((entry) => entry.id === selection.providerInstance)
    const model = this.titleCatalog
      .get(selection.providerInstance)
      ?.models.find((entry) => entry.id === selection.model)
    if (!instance || !model) return 'Title model is not known for this provider instance.'
    if (selection.effort !== null && !model.efforts.includes(selection.effort))
      return 'Title model effort is unavailable.'
    return undefined
  }
  private titleUnavailableReason(selection: TitleModelSelection) {
    if (this.profile === 'unavailable') return 'Provider is unavailable.'
    const instance = this.providers?.read().instances.find((entry) => entry.id === selection.providerInstance)
    if (!instance || !this.providers) return 'Title provider instance is unavailable.'
    return this.providers.selectionReason(instance.id, {
      provider: instance.provider,
      model: selection.model,
      effort: selection.effort
    })
  }
  private providerSetup(setup: DraftState, resetSelection = false): DraftState {
    if (!this.providers) return setup
    const { selectedId, instances } = this.providers.read()
    const instance = instances.find((entry) => entry.id === selectedId)
    const defaultSelection = this.providers.defaultSelection(selectedId) ?? null
    const availability =
      instance?.version &&
      instance.models.length &&
      !instance.catalogStale &&
      (instance.status === 'ready' || instance.status === 'unsupported' || instance.status === 'checking')
        ? {
            executable: instance.command,
            version: instance.version,
            compatibility:
              instance.status === 'unsupported'
                ? { status: 'unsupported' as const, message: instance.reason! }
                : { status: 'supported' as const },
            models: instance.models
          }
        : null
    const reason =
      instance?.status === 'checking' || instance?.status === 'unsupported'
        ? null
        : (this.providers.unavailableReason(selectedId) ?? null)
    return {
      ...setup,
      provider: instance?.provider ?? setup.provider,
      checking: this.setupPending || instance?.status === 'checking',
      selection: resetSelection ? defaultSelection : (setup.selection ?? defaultSelection),
      availability,
      error:
        this.profile === 'unavailable'
          ? `${instance?.provider ?? setup.provider} is unavailable in this scenario. Retry the check.`
          : reason
    }
  }
  private providerChanged() {
    this.rememberTitleModels()
    const identity = this.providerIdentity()
    const changed = identity !== this.setupProviderIdentity
    if (changed) {
      this.setupProviderIdentity = identity
      this.setupGeneration++
      this.setupPending = false
    }
    const setup = this.providerSetup(this.setup, changed)
    this.workControl?.refreshCapabilities()
    this.publish([
      { kind: 'draftChanged', draft: setup },
      ...[...this.sessions.values()].map((session) => this.changed(session))
    ])
  }
  private providerSelectionReason(sessionId?: string, choice?: ModelSelection) {
    if (!this.providers) return undefined
    const unavailable = this.workUnavailable(sessionId)
    if (unavailable) return unavailable
    const session = sessionId ? this.sessions.get(sessionId) : undefined
    const instanceId = session?.providerInstance ?? this.providers.read().selectedId
    const selected =
      choice ??
      (session
        ? (this.workControl?.options(session.id)?.selection ?? session.turns.at(-1)?.modelSelection)
        : this.setup.selection)
    return selected ? this.providers.selectionReason(instanceId, selected) : 'Choose an available model.'
  }
  summary(session: Session): SessionSummary {
    const turn = session.turns.at(-1)
    const { turns: _turns, items: _items, requests: _requests, ...summary } = session
    const pendingQuestions = (this.conversation?.read().questions ?? []).filter(
      (question) =>
        question.sessionId === session.id &&
        question.status === 'pending' &&
        session.turns.some((entry) => entry.id === question.turnId)
    ).length
    return {
      ...summary,
      latestTurnStatus: turn?.status ?? 'completed',
      latestTurnPreview: null,
      latestModelSelection: turn?.modelSelection ?? this.workControl?.options(session.id)?.selection ?? selection,
      pendingRequests: session.requests.filter((request) => request.status === 'pending').length + pendingQuestions,
      pendingQuestions:
        session.requests.filter((request) => request.status === 'pending' && request.question !== null).length +
        pendingQuestions,
      continuationUnavailableReason:
        (this.recoveryProfile === 'read-only'
          ? 'This saved Session has no provider conversation reference. Start a new Session to work.'
          : this.recoveryProfile === 'provider-unavailable'
            ? 'Provider is unavailable; saved history remains readable.'
            : undefined) ??
        this.workspaces?.unavailableReason(session.id) ??
        this.providers?.unavailableReason(session.providerInstance) ??
        (this.profile === 'unavailable' ? 'Provider is unavailable; saved history remains readable.' : null)
    }
  }
  private recoveryUnavailableReason() {
    if (this.recoveryProfile === 'storage-failure') return 'History storage is unavailable.'
    if (this.recoveryProfile === 'runtime-loss') return 'Earlier provider work could not be cleaned up.'
    return undefined
  }
  private workUnavailable(id?: string) {
    const workspace = id ? this.sessions.get(id)?.workspace : this.setup.workspace
    if (workspace && this.revert?.busyWorkspace(workspace)) return 'Simulated Revert is in progress.'
    const recoveryReason = this.recoveryUnavailableReason()
    if (recoveryReason) return recoveryReason
    if (!id) {
      if (this.profile === 'unavailable') return 'Provider is unavailable.'
      if (this.providers) {
        const selectedId = this.providers.read().selectedId
        return (
          this.providers.unavailableReason(selectedId) ??
          (this.setup.checking ? 'Checking setup.' : undefined) ??
          (this.setup.selection
            ? this.providers.selectionReason(selectedId, this.setup.selection)
            : 'Choose an available model.')
        )
      }
      return this.setup.checking ? 'Checking setup.' : (this.setup.error ?? undefined)
    }
    const session = this.sessions.get(id)
    return session ? (this.summary(session).continuationUnavailableReason ?? undefined) : 'Session not found.'
  }
  snapshot(): Snapshot {
    return {
      epoch: `mock-${this.runId}-${this.epochRevision}`,
      providerChecks: [],
      sequence: this.sequence,
      projects: [...this.projects.values()],
      sessions: [...this.sessions.values()].map((s) => this.summary(s)),
      providerUpdates: { checksEnabled: false, entries: [], manualCommands: [] },
      providerProfiles: [],
      restartContinuations: [],
      draft: this.setup,
      storage:
        this.recoveryProfile === 'storage-failure'
          ? {
              path: '/mock/application/history.sqlite3',
              error: 'Simulated storage read failed. Restore storage and retry.',
              fault: 'unreadable'
            }
          : null,
      runtimeRecoveryError:
        this.recoveryProfile === 'runtime-loss'
          ? 'A simulated earlier runtime could not be cleaned up. Work is blocked until recovery succeeds.'
          : null
    }
  }
  detail(id: string) {
    const session = this.sessions.get(id)
    return session ? structuredClone({ sequence: this.sequence, session }) : undefined
  }
  private publish(updates: MockWrite[]) {
    // First commit the complete transition, then publish it: every reader sees one world.
    for (const update of updates) {
      if (update.kind === 'projectChanged') this.projects.set(update.project.id, update.project)
      else if (update.kind === 'projectRemoved') this.projects.delete(update.projectId)
      else if (update.kind === 'sessionRemoved') {
        this.sessions.delete(update.sessionId)
        if (this.selected === update.sessionId) this.revert?.navigationChanged(undefined)
        this.attachments?.removeSession(update.sessionId)
      } else if (update.kind === 'draftChanged' && update.draft) this.setup = update.draft
      else if ('sessionId' in update) {
        const session = this.sessions.get(update.sessionId)
        if (!session) continue
        if (update.kind === 'turnChanged')
          session.turns = [...session.turns.filter((v) => v.id !== update.turn.id), update.turn].sort(
            (a, b) => a.position - b.position
          )
        if (update.kind === 'itemChanged')
          session.items = [...session.items.filter((v) => v.id !== update.item.id), update.item].sort(
            (a, b) => a.position - b.position
          )
        if (update.kind === 'requestChanged')
          session.requests = [...session.requests.filter((v) => v.id !== update.request.id), update.request]
        if (update.kind === 'contentAppended')
          session.items = session.items.map((item) =>
            item.id !== update.itemId
              ? item
              : update.field === 'text'
                ? { ...item, text: item.text + update.fragment }
                : { ...item, work: item.work ? { ...item.work, output: item.work.output + update.fragment } : null }
          )
      }
    }
    // Every projection is made after the full mutation, so its sequence describes
    // the same state as a simultaneous bounded read.
    const projected: EngineUpdate[] = []
    const turns = new Map<string, { sessionId: string; turnId: string }>()
    const markTurn = (sessionId: string, turnId: string) => turns.set(`${sessionId}\0${turnId}`, { sessionId, turnId })
    for (const update of updates) {
      switch (update.kind) {
        case 'sessionChanged': {
          const session = this.sessions.get(update.session.id)
          if (session) projected.push({ kind: 'sessionChanged', session: this.summary(session) })
          break
        }
        case 'turnChanged':
          if (this.sessions.get(update.sessionId)?.turns.some((turn) => turn.id === update.turn.id))
            markTurn(update.sessionId, update.turn.id)
          break
        case 'itemChanged':
        case 'contentAppended': {
          const itemId = update.kind === 'itemChanged' ? update.item.id : update.itemId
          const item = this.sessions.get(update.sessionId)?.items.find((row) => row.id === itemId)
          if (item) {
            projected.push({
              kind: 'itemChanged',
              sessionId: update.sessionId,
              item: this.projection.item(update.sessionId, itemId)
            })
            if (update.kind === 'itemChanged') markTurn(update.sessionId, item.turnId)
          }
          break
        }
        case 'requestChanged':
          if (this.sessions.get(update.sessionId)?.requests.some((row) => row.id === update.request.id)) {
            projected.push({
              kind: 'requestChanged',
              sessionId: update.sessionId,
              ...this.projection.request(update.sessionId, update.request.id)
            })
            markTurn(update.sessionId, update.request.turnId)
          }
          break
        default:
          projected.push(update)
      }
    }
    const currentQuestions = this.conversation?.read().questions ?? []
    for (const question of currentQuestions) {
      const session = this.sessions.get(question.sessionId)
      if (!session?.turns.some((turn) => turn.id === question.turnId)) continue
      if (this.publishedQuestions.has(question)) continue
      this.publishedQuestions.add(question)
      projected.push({
        kind: 'requestChanged',
        sessionId: question.sessionId,
        ...this.projection.request(question.sessionId, question.id)
      })
      markTurn(question.sessionId, question.turnId)
    }
    for (const { sessionId, turnId } of turns.values()) {
      const session = this.sessions.get(sessionId)
      if (!session?.turns.some((turn) => turn.id === turnId)) continue
      projected.push({ kind: 'turnChanged', sessionId, turn: this.projection.turn(sessionId, turnId) })
      const latest = session.turns.at(-1)
      if (latest?.id === turnId)
        projected.push({
          kind: 'sessionControlChanged',
          sessionId,
          runtimePresent: latest.status === 'working' || latest.status === 'stopping'
        })
    }
    const events: EngineEvent[] = projected.map((update) => ({ sequence: ++this.sequence, update }))
    if (events.length) for (const listener of this.listeners) listener(events)
  }
  private changed(session: Session): MockWrite {
    return { kind: 'sessionChanged', session: this.summary(session) }
  }
  private restoreTurn(sessionId: string, turnId: string) {
    const session = this.sessions.get(sessionId)
    const target = session?.turns.find((turn) => turn.id === turnId)
    if (!session || !target) return
    const removed = new Set(session.turns.filter((turn) => turn.position >= target.position).map((turn) => turn.id))
    this.workspaces?.restoreTurn(sessionId, turnId, removed)
    session.turns = session.turns.filter((turn) => !removed.has(turn.id))
    session.items = session.items.filter((item) => !removed.has(item.turnId))
    session.requests = session.requests.filter((request) => !removed.has(request.turnId))
    this.changes?.pruneTurns(sessionId, removed)
    this.history?.pruneTurns(sessionId, removed)
    this.workControl?.pruneTurns(sessionId)
    this.attachments?.pruneTurns(sessionId, removed)
    for (const listener of this.historyInvalidationListeners) listener(sessionId)
    this.conversation?.pruneTurns(sessionId, removed)
    this.publish([this.changed(session)])
  }
  private createSession(text: string, workspace = this.setup.workspace, projectId = this.setup.projectId): Session {
    const providerInstance = this.providers?.read().selectedId ?? 'default'
    const instance = this.providers?.read().instances.find((entry) => entry.id === providerInstance)
    if (this.providers && !instance) throw new Error('Selected provider instance is missing.')
    const session: Session = {
      nextWorkModes: null,
      queue: { entries: [], paused: false, pauseReason: null },
      id: this.id(),
      title: text.trim() ? text.slice(0, 64) : 'New Session',
      workspace,
      projectId,
      provider: instance?.provider ?? 'Codex',
      providerInstance,
      providerConversationReference: this.id(),
      createdAtMs: this.clock.now(),
      lastActivityAtMs: this.clock.now(),
      pinned: false,
      unread: false,
      turns: [],
      items: [],
      requests: []
    }
    this.sessions.set(session.id, session)
    return session
  }
  private item(session: Session, turn: Turn, kind: Item['kind'], text: string, completed = true): Item {
    return {
      id: this.id(),
      sessionId: session.id,
      turnId: turn.id,
      kind,
      text,
      completed,
      createdAtMs: this.clock.now(),
      position: session.items.length,
      providerReference: null,
      work: null
    }
  }
  private addTurn(
    id: string,
    text: string,
    settled = false,
    capturedOptions?: WorkOptions,
    attachmentSnapshotId?: string
  ) {
    const session = this.sessions.get(id)!
    const options =
      capturedOptions ??
      this.workControl?.options(id) ??
      (this.workControl ? { selection: this.setup.selection!, ...this.workControl.read().draft } : undefined)
    const turn: Turn = {
      workModes: null,
      id: this.id(),
      sessionId: id,
      position: session.turns.length,
      modelSelection: { ...(options?.selection ?? session.turns.at(-1)?.modelSelection ?? this.setup.selection!) },
      runtimeMode: options
        ? `${options.runtimeMode === 'read-only' ? 'Read only' : options.runtimeMode === 'full-access' ? 'Full access' : 'Workspace write'}${options.interactionMode === 'plan' ? ' · Plan' : ''}`
        : (session.turns.at(-1)?.runtimeMode ?? this.setup.runtimeMode),
      status: settled ? 'completed' : 'working',
      error: null,
      startedAtMs: this.clock.now(),
      settledAtMs: settled ? this.clock.now() + 1000 : null
    }
    session.lastActivityAtMs = this.clock.now()
    session.unread = this.selected !== id
    session.turns.push(turn)
    this.workspaces?.captureTurn(id, turn.id)
    const user = this.item(session, turn, 'userMessage', text)
    session.items.push(user)
    if (attachmentSnapshotId) {
      const result = this.attachments?.settleSend(attachmentSnapshotId, {
        accepted: true,
        sessionId: id,
        turnId: turn.id,
        messageId: user.id
      })
      if (!result?.accepted) throw new Error('Attachment capture could not be saved.')
    }
    this.changes?.started(id, turn.id)
    if (settled) {
      this.changes?.settled(id, turn.id)
      this.workspaces?.recordTurn(
        id,
        turn.id,
        this.changes?.read().sessions[id]?.turns.find((entry) => entry.turnId === turn.id)?.files ?? []
      )
      session.items.push(this.item(session, turn, 'assistantMessage', answer.text))
      return turn
    }
    this.history?.initialize(id)
    this.stage = 'working'
    this.publish([
      this.changed(session),
      { kind: 'turnChanged', sessionId: id, turn },
      { kind: 'itemChanged', sessionId: id, item: user }
    ])
    this.workControl?.started(id)
    this.conversation?.started(id, turn.id)
    this.clock.schedule(400, () => {
      if (!this.working(id, turn.id)) return
      const thinking = this.item(session, turn, 'reasoning', reasoning.text)
      this.publish([{ kind: 'itemChanged', sessionId: id, item: thinking }])
      const message = this.item(session, turn, 'assistantMessage', '', false)
      this.publish([{ kind: 'itemChanged', sessionId: id, item: message }])
      const fragments = interimReply.text.match(/.{1,12}/g) ?? []
      fragments.forEach((fragment, index) =>
        this.clock.schedule(100 * index, () => {
          if (this.working(id, turn.id))
            this.publish([
              { kind: 'contentAppended', sessionId: id, itemId: message.id, field: 'text', fragment, trimStartBytes: 0 }
            ])
        })
      )
      this.clock.schedule(700, () => {
        if (!this.working(id, turn.id)) return
        this.publish([
          { kind: 'itemChanged', sessionId: id, item: { ...message, text: interimReply.text, completed: true } }
        ])
        const tool = {
          ...this.item(session, turn, 'commandExecution', ''),
          work: {
            title: 'git log -3 --oneline',
            status: 'succeeded' as const,
            output: '9143148 Initial demo files',
            outputDroppedBytes: 0,
            changes: []
          }
        }
        this.publish([{ kind: 'itemChanged', sessionId: id, item: tool }])
        if (this.conversation) {
          const failedTool: Item = {
            ...this.item(session, turn, 'commandExecution', ''),
            work: {
              title: 'ls /nope',
              status: 'failed',
              output: 'No such file or directory',
              outputDroppedBytes: 0,
              changes: []
            }
          }
          this.publish([{ kind: 'itemChanged', sessionId: id, item: failedTool }])
        }
      })
    })
    this.clock.schedule(1800, () => {
      if (
        this.conversation &&
        (options?.runtimeMode === 'read-only' ||
          options?.runtimeMode === 'full-access' ||
          options?.interactionMode === 'plan')
      )
        this.conversation.ask(id, turn.id)
      else this.requestApproval(id, turn.id)
    })
    return turn
  }
  private working(id: string, turnId: string) {
    return this.sessions.get(id)?.turns.some((turn) => turn.id === turnId && turn.status === 'working')
  }
  private requestApproval(id: string, turnId: string) {
    if (!this.working(id, turnId)) return
    const session = this.sessions.get(id)!
    const sample = describedCommandApproval
    const request: ApprovalRequest = {
      question: null,
      id: this.id(),
      turnId,
      providerReference: this.id(),
      itemId: null,
      title: sample.title,
      subject: sample.subject ?? '',
      isCommand: true,
      reason: sample.reason ?? '',
      scope: session.workspace,
      details: '{"command":"cargo sqlx migrate run --source migrations"}',
      options: sample.options.map((option) => ({ ...option, detail: option.detail ?? '' })),
      status: 'pending',
      selectedOption: null,
      responseSubmitted: false,
      uncertain: false
    }
    session.requests.push(request)
    session.unread = this.selected !== id
    this.stage = 'approval'
    this.publish([{ kind: 'requestChanged', sessionId: id, request }, this.changed(session)])
  }
  private interruptTurn(session: Session, turn: Turn) {
    const stopping: Turn = { ...turn, status: 'stopping' }
    session.turns = session.turns.map((item) => (item.id === turn.id ? stopping : item))
    this.conversation?.interrupt(turn.id)
    this.workControl?.stopping(session.id)
    this.publish([
      ...session.requests
        .filter((request) => request.turnId === turn.id && request.status === 'pending')
        .map((request): MockWrite => ({
          kind: 'requestChanged',
          sessionId: session.id,
          request: { ...request, status: 'cancelled', responseSubmitted: false }
        })),
      { kind: 'turnChanged', sessionId: session.id, turn: stopping },
      this.changed(session)
    ])
    this.clock.schedule(500, () => this.settle(session.id, turn.id, 'interrupted'))
  }
  private settle(id: string, turnId: string, status: Turn['status'] = 'completed') {
    const session = this.sessions.get(id)
    const turn = session?.turns.find((t) => t.id === turnId)
    if (!session || !turn || (turn.status !== 'working' && turn.status !== 'stopping')) return
    const settled: Turn = {
      ...turn,
      status,
      settledAtMs: this.clock.now(),
      error:
        status === 'failed'
          ? 'The provider stopped unexpectedly. Your message and saved history remain available.'
          : null
    }
    session.turns = session.turns.map((t) => (t.id === turnId ? settled : t))
    session.unread = this.selected !== id
    session.lastActivityAtMs = this.clock.now()
    const updates: MockWrite[] = []
    if (status === 'completed')
      updates.push({
        kind: 'itemChanged',
        sessionId: id,
        item: this.item(
          session,
          settled,
          'assistantMessage',
          [
            turn.runtimeMode.includes('Plan') || turn.runtimeMode.includes('Read only')
              ? 'Prepared the review and plan. No workspace files were changed.'
              : answer.text,
            ...(this.workControl?.read().sessions[id]?.appliedGuidance ?? []).map((text) => `Guidance applied: ${text}`)
          ]
            .filter(Boolean)
            .join('\n\n')
        )
      })
    for (const request of session.requests.filter((r) => r.turnId === turnId && r.status === 'pending'))
      updates.push({
        kind: 'requestChanged',
        sessionId: id,
        request: { ...request, status: 'cancelled', responseSubmitted: false }
      })
    updates.push({ kind: 'turnChanged', sessionId: id, turn: settled }, this.changed(session))
    this.stage = 'settled'
    this.changes?.settled(id, turnId)
    this.workspaces?.recordTurn(
      id,
      turnId,
      this.changes?.read().sessions[id]?.turns.find((entry) => entry.turnId === turnId)?.files ?? []
    )
    this.conversation?.settled(turnId, status !== 'completed')
    this.publish(updates)
    this.workControl?.settled(id, status)
  }
  seed(stage: PilotStage) {
    if (stage === 'launch') return
    const session = this.createSession(prompt.text)
    this.addTurn(session.id, prompt.text)
    if (stage === 'approval' || stage === 'question' || stage === 'finalizing' || stage === 'settled')
      this.clock.advance(1800)
    if ((stage === 'question' || stage === 'finalizing') && this.conversation) {
      const request = session.requests[0]!
      void this.submit({
        kind: 'answerRequest',
        commandId: this.id(),
        sessionId: session.id,
        requestId: request.id,
        optionId: request.options[0]!.id
      })
      this.clock.advance(1000)
      if (stage === 'finalizing') {
        const question = this.conversation.read().questions.at(-1)!
        void this.conversation.answer(
          question.id,
          question.questions.map((q) => ({
            questionId: q.id,
            optionIds: q.optional ? [] : [q.options[0]!.id],
            text: ''
          })),
          this.id()
        )
        this.clock.advance(500)
      }
    }
    if (stage === 'settled') this.settle(session.id, session.turns[0]!.id)
    return session.id
  }

  submit = (command: Command): Promise<CommandReceipt> => this.submitCommand(command)
  submitWithAttachments = (
    command: SessionMessageCommand,
    snapshotId: string,
    draft?: AttachmentDraftContext
  ): Promise<CommandReceipt> => this.submitCommand(command, snapshotId, draft)
  private submitCommand = async (
    command: Command,
    attachmentSnapshotId?: string,
    draft?: AttachmentDraftContext
  ): Promise<CommandReceipt> => {
    const prior = this.receipts.get(command.commandId)
    if (prior) return prior
    const receipt: CommandReceipt = {
      commandId: command.commandId,
      accepted: true,
      sessionId: null,
      turnId: null,
      projectId: null,
      error: null
    }
    const reject = (error: string) => {
      receipt.accepted = false
      receipt.error = error
    }
    const session = 'sessionId' in command && command.sessionId ? this.sessions.get(command.sessionId) : undefined
    const attachmentSnapshot = attachmentSnapshotId
      ? this.attachments?.pendingSnapshot(attachmentSnapshotId)
      : undefined
    const matchesAttachmentTarget =
      !!attachmentSnapshot &&
      (command.kind === 'startSession'
        ? attachmentSnapshot.target.kind === 'draft' &&
          !!draft &&
          attachmentSnapshot.target.id === (draft.projectId ? `project:${draft.projectId}` : 'new') &&
          draft.projectId === this.setup.projectId &&
          draft.workspace === this.setup.workspace
        : command.kind === 'sendMessage' &&
          attachmentSnapshot.target.kind === 'session' &&
          attachmentSnapshot.target.id === command.sessionId)
    if (attachmentSnapshotId && !matchesAttachmentTarget) reject('Attachment capture is unavailable for this draft.')
    else if (this.recoveryProfile === 'storage-failure' && command.kind !== 'selectSession')
      reject('History storage is unavailable.')
    else if ((command.kind === 'startSession' || command.kind === 'sendMessage') && this.workUnavailable(session?.id))
      reject(this.workUnavailable(session?.id)!)
    else if ('sessionId' in command && command.sessionId && !session) reject('Session not found')
    else
      switch (command.kind) {
        case 'selectSession':
          this.selected = command.sessionId ?? undefined
          this.revert?.navigationChanged(this.selected)
          if (session) {
            session.unread = false
            this.publish([this.changed(session)])
          }
          break
        case 'configure': {
          if (this.providers) {
            const selectedId = this.providers.read().selectedId
            const base = this.setup.selection ?? this.providers.defaultSelection(selectedId)
            const choice = base
              ? { ...base, model: command.model ?? base.model, effort: command.effort ?? base.effort }
              : undefined
            const modelChange = command.model !== null || command.effort !== null
            const error = modelChange
              ? this.profile === 'unavailable'
                ? 'Provider is unavailable.'
                : choice
                  ? this.providers.selectionReason(selectedId, choice)
                  : (this.providers.unavailableReason(selectedId) ?? 'Choose an available model.')
              : undefined
            if (error) {
              reject(error)
              break
            }
            const generation = ++this.setupGeneration
            this.setupPending = true
            this.publish([
              {
                kind: 'draftChanged',
                draft: this.providerSetup({ ...this.setup, workspace: command.workspace, projectId: command.projectId })
              }
            ])
            this.clock.schedule(400, () => {
              if (generation !== this.setupGeneration) return
              this.setupPending = false
              const setup = modelChange && choice ? { ...this.setup, selection: choice } : this.setup
              this.publish([{ kind: 'draftChanged', draft: this.providerSetup(setup) }])
            })
            break
          }
          const generation = ++this.setupGeneration
          this.publish([
            {
              kind: 'draftChanged',
              draft: {
                ...this.setup,
                workspace: command.workspace,
                projectId: command.projectId,
                checking: true,
                error: null
              }
            }
          ])
          this.clock.schedule(400, () => {
            if (generation !== this.setupGeneration) return
            this.publish([
              {
                kind: 'draftChanged',
                draft: {
                  ...this.setup,
                  checking: false,
                  selection: {
                    ...selection,
                    model: command.model ?? selection.model,
                    effort: command.effort ?? selection.effort
                  },
                  error:
                    this.profile === 'unavailable' ? 'Codex is unavailable in this scenario. Retry the check.' : null
                }
              }
            ])
          })
          break
        }
        case 'startSession':
        case 'sendMessage': {
          if (this.profile === 'unavailable') {
            reject('Provider is unavailable')
            break
          }
          if (!command.text.trim() && !attachmentSnapshot?.attachments.length) {
            reject('Write a message first')
            break
          }
          const modelError = this.providerSelectionReason(session?.id)
          if (modelError) {
            reject(modelError)
            break
          }
          if (session?.turns.some((t) => t.status === 'working' || t.status === 'stopping')) {
            reject('Work is already active')
            break
          }
          const workspaceError = session
            ? this.workspaces?.unavailableReason(session.id)
            : this.workspaces?.workspaceUnavailableReason(this.setup.workspace)
          if (workspaceError) {
            reject(workspaceError)
            break
          }
          const workspace =
            session?.workspace ??
            (this.workspaces && !this.setup.projectId && this.setup.workspace === '/mock/workspaces/new-session'
              ? this.workspaces.managedPath()
              : this.setup.workspace)
          if (this.revert?.busyWorkspace(workspace)) {
            reject('Simulated Revert is in progress.')
            break
          }
          if (
            [...this.sessions.values()].some(
              (other) =>
                other.workspace === workspace &&
                other.turns.some((t) => t.status === 'working' || t.status === 'stopping')
            )
          ) {
            reject('Another Session is already working in this workspace')
            break
          }
          const titleSelection = !session ? (this.settings?.read().committed.titleModel ?? undefined) : undefined
          const target = session ?? this.createSession(command.text, workspace)
          receipt.sessionId = target.id
          receipt.turnId = this.addTurn(target.id, command.text, false, undefined, attachmentSnapshotId).id
          if (!session) this.workspaces?.started(target.id, titleSelection, !!command.text.trim())
          break
        }
        case 'answerRequest': {
          const request = session!.requests.find((r) => r.id === command.requestId)
          if (
            !request ||
            !this.working(session!.id, request.turnId) ||
            request.status !== 'pending' ||
            request.responseSubmitted ||
            !request.options.some((o) => o.id === command.optionId)
          ) {
            reject('Request is no longer answerable')
            break
          }
          this.publish([
            {
              kind: 'requestChanged',
              sessionId: session!.id,
              request: { ...request, responseSubmitted: true, selectedOption: command.optionId }
            }
          ])
          this.clock.schedule(500, () => {
            if (!this.working(session!.id, request.turnId)) return
            this.publish([
              {
                kind: 'requestChanged',
                sessionId: session!.id,
                request: { ...request, status: 'resolved', responseSubmitted: false, selectedOption: command.optionId }
              },
              this.changed(session!)
            ])
            if (this.conversation) this.clock.schedule(500, () => this.conversation!.ask(session!.id, request.turnId))
            else
              this.clock.schedule(1200, () =>
                this.settle(session!.id, request.turnId, this.profile === 'failure' ? 'failed' : 'completed')
              )
          })
          break
        }
        case 'interrupt': {
          const turn = session!.turns.find((t) => t.id === command.turnId)
          if (!turn || turn.status !== 'working') {
            reject('Work is no longer running')
            break
          }
          this.interruptTurn(session!, turn)
          break
        }
        case 'renameSession':
          this.workspaces?.manuallyRenamed(session!.id)
          session!.title = command.title
          this.publish([this.changed(session!)])
          break
        case 'pinSession':
          session!.pinned = command.pinned
          this.publish([this.changed(session!)])
          break
        case 'markSession':
          session!.unread = command.unread
          this.publish([this.changed(session!)])
          break
        case 'deleteSession':
          if (session!.turns.some((t) => t.status === 'working' || t.status === 'stopping'))
            reject('Stop active work before deleting this session')
          else this.publish([{ kind: 'sessionRemoved', sessionId: session!.id }])
          break
        case 'addProject':
        case 'promoteFolder': {
          const existing = [...this.projects.values()].find((p) => p.root === command.folder)
          const project = existing ?? {
            id: this.id(),
            root: command.folder,
            name: command.folder.split('/').at(-1) || 'Project',
            pinned: false,
            position: this.projects.size
          }
          receipt.projectId = project.id
          const updates: MockWrite[] = [{ kind: 'projectChanged', project }]
          if (command.kind === 'promoteFolder')
            for (const s of this.sessions.values())
              if (s.workspace === command.folder) {
                s.projectId = project.id
                updates.push(this.changed(s))
              }
          this.publish(updates)
          break
        }
        case 'renameProject':
        case 'pinProject':
        case 'moveProject':
        case 'removeProject': {
          const project = this.projects.get(command.projectId)
          if (!project) {
            reject('Project not found')
            break
          }
          if (command.kind === 'removeProject') {
            const updates: MockWrite[] = [{ kind: 'projectRemoved', projectId: project.id }]
            for (const s of this.sessions.values())
              if (s.projectId === project.id) {
                s.projectId = null
                updates.push(this.changed(s))
              }
            this.publish(updates)
          } else if (command.kind === 'moveProject') {
            const peer = [...this.projects.values()].find(
              (p) => p.pinned === project.pinned && p.position === command.position
            )
            this.publish([
              ...(peer && peer.id !== project.id
                ? [{ kind: 'projectChanged' as const, project: { ...peer, position: project.position } }]
                : []),
              { kind: 'projectChanged', project: { ...project, position: command.position } }
            ])
          } else
            this.publish([
              {
                kind: 'projectChanged',
                project: {
                  ...project,
                  ...(command.kind === 'renameProject'
                    ? { name: command.name }
                    : command.kind === 'pinProject'
                      ? { pinned: command.pinned }
                      : {})
                }
              }
            ])
          break
        }
      }
    if (!receipt.accepted && attachmentSnapshotId && matchesAttachmentTarget)
      this.attachments?.settleSend(attachmentSnapshotId, { accepted: false })
    this.receipts.set(command.commandId, receipt)
    return receipt
  }
  setRecoveryProfile(profile: MockWorld['recoveryProfile']) {
    this.recoveryProfile = profile
    for (const id of this.sessions.keys()) this.workControl?.started(id)
    this.publish([
      { kind: 'draftChanged', draft: this.setup },
      ...[...this.sessions.values()].map((session) => this.changed(session))
    ])
  }
  private cancelRecoveryCountdowns() {
    for (const [id, state] of Object.entries(this.history?.read().sessions ?? {}))
      if (state.recovery?.autoContinueAt !== undefined) void this.history?.cancelContinuation(id, this.id())
  }
  simulateWindowClose() {
    this.closedWindowStopsWork = !this.settings?.read().committed.keepRunning
    if (!this.closedWindowStopsWork) return
    this.cancelRecoveryCountdowns()
    for (const session of this.sessions.values()) {
      const active = session.turns.find((turn) => turn.status === 'working')
      if (active) this.interruptTurn(session, active)
      else this.workControl?.stopping(session.id)
    }
  }
  simulateWindowOpen() {
    this.closedWindowStopsWork = false
  }
  simulateRestart() {
    this.epochRevision++
    this.revert?.cancel()
    this.closedWindowStopsWork = false
    this.settings?.restart()
    if (this.settings) this.history?.setAutoContinue(this.settings.read().committed.autoContinue)
    this.diagnostics?.restart()
    this.workControl?.simulateRestart()
    for (const session of this.sessions.values()) {
      // Every Session is reconstructed from completed durable Items, including previously stopped work.
      session.items = session.items.filter((item) => item.completed)
      const expiredRequests = session.requests
        .filter((request) => request.status === 'pending')
        .map((request) => request.id)
      session.requests = session.requests.map((request) =>
        request.status === 'pending'
          ? {
              ...request,
              status: 'expired',
              uncertain: request.uncertain || request.responseSubmitted,
              responseSubmitted: false
            }
          : request
      )
      for (const turn of session.turns) this.conversation?.expire(turn.id)
      this.publish([
        ...session.requests
          .filter((request) => expiredRequests.includes(request.id))
          .map((request): MockWrite => ({
            kind: 'requestChanged',
            sessionId: session.id,
            request
          })),
        this.changed(session)
      ])
      const turn = session.turns.at(-1)
      if (!turn || (turn.status !== 'working' && turn.status !== 'stopping')) continue
      const eligible = turn.status === 'working'
      this.settle(session.id, turn.id, 'interrupted')
      if (eligible)
        this.history?.restartInterrupted(
          session.id,
          turn.id,
          'Completed messages were saved. Continue when ready; pending requests are closed.',
          true
        )
    }
    this.providers?.restartChecks()
  }
  close() {
    this.revert?.close()
    this.attachments?.close()
    this.editors?.attempts.close()
    this.settings?.close()
    this.diagnostics?.close()
    this.changes?.close()
    this.history?.close()
    this.workControl?.close()
    this.workspaces?.close()
    this.conversation?.close()
    this.providers?.close()
    this.clock.close()
    this.listeners.clear()
    this.historyInvalidationListeners.clear()
  }
}
